//! The phone library's log: what went wrong that is for whoever looks into it, never for him. On the phone it goes
//! to the system's log (syslog, which iOS keeps in its unified log, where the console and a sysdiagnose read it);
//! standard error is read by nothing there. Elsewhere (tests, a terminal) it goes to standard error.
//! Nothing he or an agent said, no key and no address is ever written here.

/// Write one line to the log, prefixed with `airband: `.
pub(crate) fn line(text: impl std::fmt::Display) {
    let text = format!("airband: {text}");
    #[cfg(target_os = "ios")]
    system(&text);
    #[cfg(not(target_os = "ios"))]
    eprintln!("{text}");
}

#[cfg(target_os = "ios")]
fn system(text: &str) {
    use std::ffi::{CString, c_char, c_int};
    unsafe extern "C" {
        fn syslog(priority: c_int, format: *const c_char, ...);
    }
    /// syslog's level for a normal but significant condition.
    const LOG_NOTICE: c_int = 5;
    // a line with a NUL in it is cut there: the log takes C strings
    let text = CString::new(text.split('\0').next().unwrap_or_default()).unwrap_or_default();
    // SAFETY: both are NUL-terminated C strings that live until the call returns, and the format takes one
    // string argument, which is given.
    unsafe { syslog(LOG_NOTICE, c"%s".as_ptr(), text.as_ptr()) };
}
