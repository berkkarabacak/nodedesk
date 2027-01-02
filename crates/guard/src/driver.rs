//! Sets up the driver of the virtual screen, which is in `driver/`, and removes it. Both need the rights of an
//! administrator.
//!
//! Windows only takes drivers that somebody has signed whom this PC trusts. Nobody outside has to do that: this makes a
//! certificate that is good for this PC only, signs the driver with it once, and forgets the key. The key is never
//! written anywhere. So nothing else can ever be signed with it, and the certificate is no danger to the PC.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::ptr;
use windows::core::{w, Error, Owned, HRESULT, HSTRING, PCSTR, PCWSTR};
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Foundation::{E_OUTOFMEMORY, SYSTEMTIME};
use windows::Win32::Security::Cryptography::*;
use windows::Win32::System::Memory::{GetProcessHeap, HeapAlloc, HEAP_ZERO_MEMORY};
use windows::Win32::System::SystemInformation::{GetSystemTime, GetSystemWindowsDirectoryW};

const LIBRARY: &[u8] = include_bytes!("../../../driver/built/nodedesk-screen.dll");
/// It has a line that is different for each library, see `driver/build.ps1`.
const ABOUT: &[u8] = include_bytes!("../../../driver/built/nodedesk-screen.inf");
/// The list of both, which is what gets signed.
const LIST: &[u8] = include_bytes!("../../../driver/built/nodedesk-screen.cat");

/// By this word Windows finds the driver for the screen.
const KIND: &[u8] = b"NodeDeskScreen";
/// The owner of the certificate. Everything that has this name is ours.
const OWNER: PCWSTR = w!("NodeDesk virtual screen");
/// The certificate has to be in both, and in no other.
const TRUSTED: [PCWSTR; 2] = [w!("Root"), w!("TrustedPublisher")];
/// It may only be used for programs.
const PROGRAMS: PCSTR = windows::core::s!("1.3.6.1.5.5.7.3.3");
const ENCODED: CERT_QUERY_ENCODING_TYPE = CERT_QUERY_ENCODING_TYPE(X509_ASN_ENCODING.0 | PKCS_7_ASN_ENCODING.0);

/// Does nothing if this version is there already. `folder` is one that only administrators can change.
pub fn set_up(folder: &Path) -> io::Result<()> {
    let there = ours();
    if there.len() == 1 && fs::read(&there[0]).is_ok_and(|about| about == ABOUT) && TRUSTED.iter().all(|store| count(*store) == 1) {
        return Ok(());
    }
    remove();
    let folder = folder.join("screen");
    fs::create_dir_all(&folder)?;
    let about = folder.join("nodedesk-screen.inf");
    let list = folder.join("nodedesk-screen.cat");
    let done = (|| {
        fs::write(folder.join("nodedesk-screen.dll"), LIBRARY)?;
        fs::write(&about, ABOUT)?;
        fs::write(&list, LIST)?;
        sign(&list)?;
        add(&about)
    })();
    // Windows has its own copy now.
    fs::remove_dir_all(&folder).ok();
    if done.is_err() {
        remove();
    }
    done
}

/// Takes away everything that [`set_up`] has made.
pub fn remove() {
    // SAFETY: every text ends with a zero. If something is not there, there is nothing to do.
    unsafe {
        let mut device = 0;
        let name = w!("SWD\\NodeDesk\\0");
        if CM_Locate_DevNodeW(&mut device, name, CM_LOCATE_DEVNODE_PHANTOM) == CR_SUCCESS {
            CM_Uninstall_DevNode(device, 0);
        }
        for about in ours() {
            if let Some(name) = about.file_name() {
                let _ = SetupUninstallOEMInfW(&HSTRING::from(name), SUOI_FORCEDELETE, None);
            }
        }
    }
    for store in TRUSTED {
        forget(store).ok();
    }
}

/// What Windows has of this driver. It gives each a name of its own.
fn ours() -> Vec<PathBuf> {
    let mut windows = [0u16; 260];
    // SAFETY: Windows writes no more than there is room for.
    let length = unsafe { GetSystemWindowsDirectoryW(Some(&mut windows)) } as usize;
    let folder = PathBuf::from(String::from_utf16_lossy(&windows[..length.min(windows.len())])).join("INF");
    let files = fs::read_dir(folder).into_iter().flatten().flatten().map(|file| file.path());
    let ours = |path: &PathBuf| {
        let name = path.file_name().map(|name| name.to_string_lossy().to_lowercase()).unwrap_or_default();
        name.starts_with("oem") && name.ends_with(".inf")
            && fs::read(path).is_ok_and(|about| about.windows(KIND.len()).any(|part| part == KIND))
    };
    files.filter(ours).collect()
}

/// Gives the driver to Windows. Nothing is asked, because the PC trusts the certificate.
fn add(about: &Path) -> io::Result<()> {
    // SAFETY: the texts live until this returns.
    unsafe {
        let _ = SetupSetNonInteractiveMode(true);
        Ok(SetupCopyOEMInfW(&HSTRING::from(about), None, SPOST_PATH, SP_COPY_STYLE(0), None, None, None)?)
    }
}

fn sign(list: &Path) -> io::Result<()> {
    let (key, certificate) = signer()?;
    // SAFETY: both live until this returns.
    unsafe {
        let encoded = std::slice::from_raw_parts((*certificate.0).pbCertEncoded, (*certificate.0).cbCertEncoded as usize);
        for store in TRUSTED {
            let store = open(store)?;
            CertAddEncodedCertificateToStore(Some(store.0), X509_ASN_ENCODING, encoded, CERT_STORE_ADD_REPLACE_EXISTING, None)?;
        }
        sign_with(*key, certificate.0, list)
    }
}

/// A new key and a certificate for it. The key is gone as soon as it is dropped.
fn signer() -> io::Result<(Owned<NCRYPT_KEY_HANDLE>, Certificate)> {
    // SAFETY: every handle is closed once.
    unsafe {
        let mut provider = NCRYPT_PROV_HANDLE::default();
        NCryptOpenStorageProvider(&mut provider, MS_KEY_STORAGE_PROVIDER, 0)?;
        let provider = Owned::new(provider);
        let mut key = NCRYPT_KEY_HANDLE::default();
        // Without a name it is only in the memory of this program.
        NCryptCreatePersistedKey(*provider, &mut key, BCRYPT_RSA_ALGORITHM, None, CERT_KEY_SPEC(0), NCRYPT_FLAGS(0))?;
        let key = Owned::new(key);
        NCryptSetProperty(NCRYPT_HANDLE(key.0), NCRYPT_LENGTH_PROPERTY, &3072u32.to_le_bytes(), NCRYPT_FLAGS(0))?;
        NCryptFinalizeKey(*key, NCRYPT_FLAGS(0))?;
        let certificate = certificate(*key)?;
        Ok((key, certificate))
    }
}

/// For programs on this PC, and not for making other certificates.
unsafe fn certificate(key: NCRYPT_KEY_HANDLE) -> io::Result<Certificate> {
    let owner = format!("CN=\"{}\"", OWNER.to_string().unwrap_or_default());
    let owner = HSTRING::from(owner);
    let mut length = 0;
    CertStrToNameW(X509_ASN_ENCODING, &owner, CERT_X500_NAME_STR, None, None, &mut length, None)?;
    let mut name = vec![0; length as usize];
    CertStrToNameW(X509_ASN_ENCODING, &owner, CERT_X500_NAME_STR, None, Some(name.as_mut_ptr()), &mut length, None)?;
    let name = blob(&mut name);

    let mut use_for = [windows::core::PSTR(PROGRAMS.0.cast_mut())];
    let uses = CTL_USAGE { cUsageIdentifier: 1, rgpszUsageIdentifier: use_for.as_mut_ptr() };
    let mut uses = encode(X509_ENHANCED_KEY_USAGE, (&raw const uses).cast())?;
    let end = CERT_BASIC_CONSTRAINTS2_INFO::default();
    let mut end = encode(X509_BASIC_CONSTRAINTS2, (&raw const end).cast())?;
    let extension = |kind: PCSTR, value: &mut Vec<u8>| CERT_EXTENSION {
        pszObjId: windows::core::PSTR(kind.0.cast_mut()),
        fCritical: true.into(),
        Value: blob(value),
    };
    let mut list = [extension(szOID_ENHANCED_KEY_USAGE, &mut uses), extension(szOID_BASIC_CONSTRAINTS2, &mut end)];
    let extensions = CERT_EXTENSIONS { cExtension: list.len() as u32, rgExtension: list.as_mut_ptr() };
    let how = CRYPT_ALGORITHM_IDENTIFIER {
        pszObjId: windows::core::PSTR(szOID_RSA_SHA256RSA.0.cast_mut()),
        ..Default::default()
    };
    // The clock of the PC may be wrong a little, and the first of January exists in every year.
    let now = GetSystemTime();
    let first = |year| SYSTEMTIME { wYear: year, wMonth: 1, wDay: 1, ..Default::default() };
    let certificate = CertCreateSelfSignCertificate(
        Some(HCRYPTPROV_OR_NCRYPT_KEY_HANDLE(key.0)), &name, CERT_CREATE_SELFSIGN_NO_KEY_INFO, None, Some(&how),
        Some(&first(now.wYear - 1)), Some(&first(now.wYear + 30)), Some(&extensions),
    );
    if certificate.is_null() { Err(Error::from_thread().into()) } else { Ok(Certificate(certificate)) }
}

/// The function for this in Windows only knows keys on the disk or asks somebody else, which is [`digest`] here.
unsafe fn sign_with(key: NCRYPT_KEY_HANDLE, certificate: *const CERT_CONTEXT, list: &Path) -> io::Result<()> {
    let list = HSTRING::from(list);
    let file = SIGNER_FILE_INFO { cbSize: size_of::<SIGNER_FILE_INFO>() as u32, pwszFileName: PCWSTR(list.as_ptr()), ..Default::default() };
    let mut index = 0;
    let subject = SIGNER_SUBJECT_INFO {
        cbSize: size_of::<SIGNER_SUBJECT_INFO>() as u32,
        pdwIndex: &mut index,
        dwSubjectChoice: SIGNER_SUBJECT_FILE,
        Anonymous: SIGNER_SUBJECT_INFO_0 { pSignerFileInfo: (&raw const file).cast_mut() },
    };
    let by = SIGNER_CERT_STORE_INFO {
        cbSize: size_of::<SIGNER_CERT_STORE_INFO>() as u32,
        pSigningCert: certificate,
        dwCertPolicy: SIGNER_CERT_POLICY_CHAIN,
        ..Default::default()
    };
    let by = SIGNER_CERT {
        cbSize: size_of::<SIGNER_CERT>() as u32,
        dwCertChoice: SIGNER_CERT_STORE,
        Anonymous: SIGNER_CERT_0 { pCertStoreInfo: (&raw const by).cast_mut() },
        ..Default::default()
    };
    let how = SIGNER_SIGNATURE_INFO {
        cbSize: size_of::<SIGNER_SIGNATURE_INFO>() as u32,
        algidHash: CALG_SHA_256,
        ..Default::default()
    };
    let mut key = key.0.to_ne_bytes();
    let mut key = blob(&mut key);
    let ask = SIGNER_DIGEST_SIGN_INFO {
        cbSize: size_of::<SIGNER_DIGEST_SIGN_INFO>() as u32,
        dwDigestSignChoice: 1,
        Anonymous: SIGNER_DIGEST_SIGN_INFO_0 { pfnAuthenticodeDigestSign: Some(digest) },
        pMetadataBlob: &mut key,
        ..Default::default()
    };
    let mut signed = ptr::null_mut();
    SignerSignEx3(SPC_DIGEST_SIGN_FLAG, &subject, &by, &how, None, None, None, None, None, None, &mut signed, None, Some(&ask), None)?;
    SignerFreeSignerContext(signed).ok();
    Ok(())
}

/// Windows asks for the signature of these few bytes. `key` is what [`sign_with`] has passed on.
unsafe extern "system" fn digest(
    _certificate: *const CERT_CONTEXT, key: *const CRYPT_INTEGER_BLOB, _kind: ALG_ID, bytes: *const u8, length: u32, to: *mut CRYPT_INTEGER_BLOB,
) -> HRESULT {
    let key = NCRYPT_KEY_HANDLE((*key).pbData.cast::<usize>().read_unaligned());
    let bytes = std::slice::from_raw_parts(bytes, length as usize);
    let how = BCRYPT_PKCS1_PADDING_INFO { pszAlgId: BCRYPT_SHA256_ALGORITHM };
    let how = Some((&raw const how).cast());
    let sign = || {
        let mut length = 0;
        NCryptSignHash(key, how, bytes, None, &mut length, NCRYPT_PAD_PKCS1_FLAG)?;
        // Windows frees it in this way.
        let room = HeapAlloc(GetProcessHeap()?, HEAP_ZERO_MEMORY, length as usize).cast::<u8>();
        if room.is_null() {
            return Err(E_OUTOFMEMORY.into());
        }
        *to = CRYPT_INTEGER_BLOB { cbData: length, pbData: room };
        let room = std::slice::from_raw_parts_mut(room, length as usize);
        NCryptSignHash(key, how, bytes, Some(room), &mut length, NCRYPT_PAD_PKCS1_FLAG)
    };
    sign().map_or_else(|error| error.code(), |()| HRESULT(0))
}

fn encode(kind: PCSTR, what: *const core::ffi::c_void) -> io::Result<Vec<u8>> {
    let mut length = 0;
    // SAFETY: the first call only says how much room is needed.
    unsafe {
        CryptEncodeObjectEx(X509_ASN_ENCODING, kind, what, CRYPT_ENCODE_OBJECT_FLAGS(0), None, None, &mut length)?;
        let mut bytes = vec![0u8; length as usize];
        let to = Some(bytes.as_mut_ptr().cast());
        CryptEncodeObjectEx(X509_ASN_ENCODING, kind, what, CRYPT_ENCODE_OBJECT_FLAGS(0), None, to, &mut length)?;
        bytes.truncate(length as usize);
        Ok(bytes)
    }
}

fn blob(bytes: &mut [u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB { cbData: bytes.len() as u32, pbData: bytes.as_mut_ptr() }
}

struct Certificate(*const CERT_CONTEXT);

impl Drop for Certificate {
    fn drop(&mut self) {
        // SAFETY: freed once.
        let _ = unsafe { CertFreeCertificateContext(Some(self.0)) };
    }
}

struct Store(HCERTSTORE);

impl Drop for Store {
    fn drop(&mut self) {
        // SAFETY: closed once.
        unsafe { CertCloseStore(Some(self.0), 0) }.ok();
    }
}

/// One of the lists of certificates that count for the whole PC.
fn open(name: PCWSTR) -> io::Result<Store> {
    let flags = CERT_OPEN_STORE_FLAGS(CERT_SYSTEM_STORE_LOCAL_MACHINE_ID << CERT_SYSTEM_STORE_LOCATION_SHIFT);
    // SAFETY: the name lives until this returns.
    Ok(Store(unsafe { CertOpenStore(CERT_STORE_PROV_SYSTEM_W, ENCODED, None, flags, Some(name.0.cast()))? }))
}

/// The next certificate of ours after this one, which it frees.
unsafe fn next(store: &Store, before: *const CERT_CONTEXT) -> *const CERT_CONTEXT {
    let before = (!before.is_null()).then_some(before);
    CertFindCertificateInStore(store.0, ENCODED, 0, CERT_FIND_SUBJECT_STR_W, Some(OWNER.0.cast()), before)
}

fn count(name: PCWSTR) -> usize {
    let Ok(store) = open(name) else { return 0 };
    let (mut count, mut one) = (0, ptr::null());
    // SAFETY: each one is given back, which also frees it.
    unsafe {
        loop {
            one = next(&store, one);
            if one.is_null() {
                return count;
            }
            count += 1;
        }
    }
}

fn forget(name: PCWSTR) -> io::Result<()> {
    let store = open(name)?;
    // SAFETY: deleting one frees it, so each search begins anew.
    unsafe {
        loop {
            let one = next(&store, ptr::null());
            if one.is_null() {
                return Ok(());
            }
            CertDeleteCertificateFromStore(one)?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_files_belong_together() {
        use sha2::{Digest, Sha256};
        let about = String::from_utf8(ABOUT.to_vec()).unwrap();
        assert!(about.contains(&format!("{:x}", Sha256::digest(LIBRARY))), "run driver/build.ps1 again");
        assert!(ABOUT.windows(KIND.len()).any(|part| part == KIND));
        // Without the newest sources it would be another driver than the one that people can read.
        let source = include_bytes!("../../../driver/screen.cpp");
        let source: Vec<u8> = source.iter().copied().filter(|byte| *byte != b'\r').collect();
        assert!(about.contains(&format!("{:x}", Sha256::digest(source))), "run driver/build.ps1 again");
    }

    #[test]
    fn a_list_can_be_signed_without_a_key_on_the_disk() {
        let file = std::env::temp_dir().join(format!("nodedesk-screen-{}.cat", std::process::id()));
        fs::write(&file, LIST).unwrap();
        let (key, certificate) = signer().unwrap();
        // SAFETY: both live until this returns. Nothing gets into the lists of Windows.
        unsafe { sign_with(*key, certificate.0, &file) }.unwrap();
        assert!(fs::read(&file).unwrap().len() > LIST.len() + 1000);
        fs::remove_file(file).unwrap();
    }
}
