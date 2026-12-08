use std::{
    ffi::{CStr, CString, c_char},
    io,
    os::unix::ffi::OsStrExt,
    path::Path,
};

const TEXT_DOMAIN: &CStr = c"magicbookartd";

unsafe extern "C" {
    fn bindtextdomain(domain: *const c_char, directory: *const c_char) -> *mut c_char;
    fn bind_textdomain_codeset(domain: *const c_char, codeset: *const c_char) -> *mut c_char;
    fn dgettext(domain: *const c_char, message: *const c_char) -> *mut c_char;
}

pub(crate) fn initialize() -> io::Result<()> {
    let executable = std::env::current_exe()?;
    let prefix = executable
        .parent()
        .and_then(Path::parent)
        .unwrap_or(Path::new("/usr"));
    let directory = CString::new(prefix.join("share/locale").as_os_str().as_bytes())?;
    unsafe {
        libc::setlocale(libc::LC_MESSAGES, c"".as_ptr());
        if bindtextdomain(TEXT_DOMAIN.as_ptr(), directory.as_ptr()).is_null()
            || bind_textdomain_codeset(TEXT_DOMAIN.as_ptr(), c"UTF-8".as_ptr()).is_null()
        {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

pub(crate) fn gettext(message: &str) -> String {
    let id = CString::new(message).expect("gettext message ID contains a NUL byte");
    let translation = unsafe { dgettext(TEXT_DOMAIN.as_ptr(), id.as_ptr()) };
    if translation.is_null() {
        message.to_owned()
    } else {
        unsafe { CStr::from_ptr(translation) }
            .to_string_lossy()
            .into_owned()
    }
}
