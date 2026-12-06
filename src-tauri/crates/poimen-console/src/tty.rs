//! The local terminal: raw mode and size, behind a trait so the session logic is testable.

use std::io;

pub trait Terminal {
    fn enable_raw(&mut self) -> io::Result<()>;
    fn disable_raw(&mut self) -> io::Result<()>;
    /// Columns and rows of the window.
    fn size(&self) -> (u16, u16);
}

/// The process's terminal, through crossterm (termios on Unix, console modes on Windows).
pub struct LocalTerminal;

impl Terminal for LocalTerminal {
    fn enable_raw(&mut self) -> io::Result<()> {
        crossterm::terminal::enable_raw_mode()
    }
    fn disable_raw(&mut self) -> io::Result<()> {
        crossterm::terminal::disable_raw_mode()
    }
    fn size(&self) -> (u16, u16) {
        crossterm::terminal::size().unwrap_or((80, 24))
    }
}

/// Raw mode for the life of the guard: restored on drop, so also on an error or a panic.
pub struct RawGuard<'a, T: Terminal> {
    tty: &'a mut T,
}

impl<'a, T: Terminal> RawGuard<'a, T> {
    pub fn new(tty: &'a mut T) -> io::Result<Self> {
        tty.enable_raw()?;
        Ok(Self { tty })
    }

    pub fn size(&self) -> (u16, u16) {
        self.tty.size()
    }
}

impl<T: Terminal> Drop for RawGuard<'_, T> {
    fn drop(&mut self) {
        let _ = self.tty.disable_raw();
    }
}

/// Writes one line of a message to `w`, ignoring a failed write: after the window closed, stderr
/// is a pty that is gone, and `eprintln!` would panic and abort the process (#1773).
pub fn note(w: &mut impl io::Write, msg: std::fmt::Arguments<'_>) {
    let _ = writeln!(w, "{msg}");
}

/// `eprintln!` that never panics: [`note`] to stderr.
#[macro_export]
macro_rules! note {
    ($($arg:tt)*) => {
        $crate::tty::note(&mut ::std::io::stderr(), format_args!($($arg)*))
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Gone;
    impl io::Write for Gone {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::from_raw_os_error(5))
        }
        fn flush(&mut self) -> io::Result<()> {
            Err(io::Error::from_raw_os_error(5))
        }
    }

    #[test]
    fn a_note_to_a_closed_terminal_does_not_panic() {
        note(
            &mut Gone,
            format_args!("[interrupted; the terminals keep running]"),
        );
        let mut out = Vec::new();
        note(&mut out, format_args!("[detached{}]", "!"));
        assert_eq!(out, b"[detached!]\n");
    }

    #[derive(Default)]
    struct Fake {
        raw: bool,
        calls: Vec<&'static str>,
    }
    impl Terminal for Fake {
        fn enable_raw(&mut self) -> io::Result<()> {
            self.raw = true;
            self.calls.push("on");
            Ok(())
        }
        fn disable_raw(&mut self) -> io::Result<()> {
            self.raw = false;
            self.calls.push("off");
            Ok(())
        }
        fn size(&self) -> (u16, u16) {
            (80, 24)
        }
    }

    #[test]
    fn guard_restores_on_drop_and_on_panic() {
        let mut t = Fake::default();
        {
            let g = RawGuard::new(&mut t).unwrap();
            assert_eq!(g.size(), (80, 24));
        }
        assert!(!t.raw);
        assert_eq!(t.calls, ["on", "off"]);

        let mut t = Fake::default();
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _g = RawGuard::new(&mut t).unwrap();
            panic!("boom");
        }));
        assert!(r.is_err());
        assert!(!t.raw);
    }
}
