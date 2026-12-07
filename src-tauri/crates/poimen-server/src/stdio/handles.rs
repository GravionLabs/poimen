//! The standard handles of the bridge on Windows, kept from the server it starts. The only code of
//! this crate that calls the OS: std's safe `CommandExt::inherit_handles` needs Rust 1.101.
#![allow(unsafe_code)]

use std::io;
use std::os::windows::io::{AsRawHandle, RawHandle};

use winapi::um::handleapi::{INVALID_HANDLE_VALUE, SetHandleInformation};
use winapi::um::winbase::HANDLE_FLAG_INHERIT;

/// Makes stdin, stdout and stderr of this process non-inheritable. Windows hands every inheritable
/// handle to a child, also when the child's own stdio is `NUL`: a server that held the pipes of an
/// ssh session would keep the session without an end of file after the bridge ended.
pub(super) fn keep_std_handles() -> io::Result<()> {
    for handle in [
        io::stdin().as_raw_handle(),
        io::stdout().as_raw_handle(),
        io::stderr().as_raw_handle(),
    ] {
        keep(handle)?;
    }
    Ok(())
}

fn keep(handle: RawHandle) -> io::Result<()> {
    // A process without this standard handle has nothing to pass on.
    if handle.is_null() || handle == INVALID_HANDLE_VALUE as RawHandle {
        return Ok(());
    }
    // SAFETY: the call takes the handle by value and reads or writes no memory of this process; a
    // handle that is not open is an error it returns.
    if unsafe { SetHandleInformation(handle.cast(), HANDLE_FLAG_INHERIT, 0) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
