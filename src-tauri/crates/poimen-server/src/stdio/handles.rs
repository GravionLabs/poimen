//! The handles of the bridge on Windows, kept from the server it starts. The only code of
//! this crate that calls the OS: std's safe `CommandExt::inherit_handles` needs Rust 1.101.
#![allow(unsafe_code)]

use std::io;
use std::os::windows::io::{AsRawHandle, RawHandle};

use winapi::um::handleapi::{INVALID_HANDLE_VALUE, SetHandleInformation};
use winapi::um::winbase::HANDLE_FLAG_INHERIT;

/// The highest handle value `keep_handles` looks at. Handle values are multiples of four that the
/// kernel hands out from the bottom; a bridge is a new process with a few dozen of them.
const LAST_HANDLE: usize = 0x1_0000;

/// Makes every handle of this process non-inheritable, the standard ones first. Windows hands every
/// inheritable handle to a child, also when the child's own stdio is `NUL`: a server that held the
/// pipes of an ssh session would keep the session without an end of file after the bridge ended.
/// The standard handles are not all of them: Windows PowerShell 5.1 gives a command pipes of its
/// own and still passes on the inheritable ones of its session, under values this process does not
/// know. The bridge starts nothing but the server, so no child of it needs a handle.
pub(super) fn keep_handles() -> io::Result<()> {
    for handle in [
        io::stdin().as_raw_handle(),
        io::stdout().as_raw_handle(),
        io::stderr().as_raw_handle(),
    ] {
        keep(handle)?;
    }
    for value in (4..=LAST_HANDLE).step_by(4) {
        let handle: RawHandle = std::ptr::without_provenance_mut(value);
        // SAFETY: as in `keep`. A value that is no open handle is an error, which is the answer
        // for most of them and is not reported.
        unsafe { SetHandleInformation(handle.cast(), HANDLE_FLAG_INHERIT, 0) };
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
