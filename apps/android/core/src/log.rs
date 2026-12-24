//! One line for every important step, to find faults with. The lines never hold
//! names, ids, keys, tokens or anything a person typed or copied.

#[cfg(target_os = "android")]
pub fn say(text: &str) {
    #[link(name = "log")]
    extern "C" {}
    const INFO: std::ffi::c_int = 4;
    if let Ok(text) = std::ffi::CString::new(text) {
        // SAFETY: both texts end with a zero and outlive the call.
        unsafe { ndk_sys::__android_log_write(INFO, c"NodeDesk".as_ptr(), text.as_ptr()) };
    }
}

#[cfg(not(target_os = "android"))]
pub fn say(text: &str) {
    println!("{text}");
}
