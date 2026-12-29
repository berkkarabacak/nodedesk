//! The network cards that may wake this PC when it sleeps.

use std::collections::HashSet;
use windows::core::PWSTR;
use windows::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, NO_ERROR};
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Networking::WinSock::AF_UNSPEC;
use windows::Win32::System::Power::{DevicePowerClose, DevicePowerEnumDevices, DevicePowerOpen};

/// Of `powrprof.h`: only devices that are there and may wake the PC, as somebody has set it in the Device Manager.
const THERE: u32 = 0x2000_0000;
const MAY_WAKE: u32 = 0x0800_0000;

/// Their numbers, twelve hexadecimal digits each. Empty if this PC cannot be woken over the network.
pub fn wakers() -> Vec<String> {
    let allowed = allowed();
    if allowed.is_empty() {
        return vec![];
    }
    // The list of all network cards. Windows says how much room it needs, which may be more a moment later.
    let mut size = 16_384;
    for _ in 0..4 {
        let mut room = vec![0u64; size as usize / 8 + 1];
        let first = room.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        let flags = GAA_FLAG_SKIP_UNICAST | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
        match unsafe { GetAdaptersAddresses(AF_UNSPEC.0.into(), flags, None, Some(first), &mut size) } {
            code if code == NO_ERROR.0 => return unsafe { list(first, &allowed) },
            code if code == ERROR_BUFFER_OVERFLOW.0 => {}
            _ => break,
        }
    }
    vec![]
}

/// # Safety
/// `next` is what `GetAdaptersAddresses` has written.
unsafe fn list(mut next: *const IP_ADAPTER_ADDRESSES_LH, allowed: &HashSet<String>) -> Vec<String> {
    let mut found = vec![];
    while let Some(card) = unsafe { next.as_ref() } {
        next = card.Next;
        // One without a network has nobody who could call.
        let real = matches!(card.IfType, IF_TYPE_ETHERNET_CSMACD | IF_TYPE_IEEE80211) && card.OperStatus == IfOperStatusUp;
        if !real || card.PhysicalAddressLength != 6 || card.Description.is_null() {
            continue;
        }
        let name = unsafe { card.Description.to_string() }.unwrap_or_default();
        if allowed.contains(&name) {
            found.push(card.PhysicalAddress[..6].iter().map(|byte| format!("{byte:02x}")).collect());
        }
    }
    found
}

/// The names of all devices that may wake this PC, network cards and others.
fn allowed() -> HashSet<String> {
    let mut names = HashSet::new();
    unsafe {
        if !DevicePowerOpen(None) {
            return names;
        }
        for index in 0..200 {
            let mut room = [0u16; 512];
            let mut size = size_of_val(&room) as u32;
            if !DevicePowerEnumDevices(index, THERE | MAY_WAKE, 0, Some(room.as_mut_ptr().cast()), &mut size) {
                break;
            }
            // Always with an end, whatever Windows wrote.
            room[511] = 0;
            names.insert(PWSTR(room.as_mut_ptr()).to_string().unwrap_or_default());
        }
        let _ = DevicePowerClose();
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_card_has_a_number_that_can_be_called() {
        for card in wakers() {
            assert!(card.len() == 12 && card.bytes().all(|b| b.is_ascii_hexdigit()), "{} digits", card.len());
        }
    }

    /// Says how many there are and not which, because the numbers belong to the owner of this PC.
    #[test]
    #[ignore = "different on every PC"]
    fn how_many() {
        println!("{} devices may wake this PC, {} of them are network cards", allowed().len(), wakers().len());
    }
}
