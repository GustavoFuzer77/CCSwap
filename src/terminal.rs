//! Closing Claude without leaving the terminal in a mess.

use std::io::{IsTerminal, Write};
use std::process::Child;
use std::thread::sleep;
use std::time::{Duration, Instant};

const GRACE: Duration = Duration::from_secs(8);

/// Turns off what a full-screen interface may have left on: alternate screen,
/// mouse, focus, paste, extended keyboard, cursor and colors.
fn reset_screen() {
    let mut out = std::io::stdout();
    if out.is_terminal() {
        let _ = out.write_all(
            b"\x1b[?1049l\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1006l\x1b[?1004l\x1b[?2004l\x1b[<u\x1b[>4m\x1b[?25h\x1b[0m\r\n",
        );
        let _ = out.flush();
    }
}

fn exited(child: &mut Child, wait: Duration) -> bool {
    let start = Instant::now();
    loop {
        if !matches!(child.try_wait(), Ok(None)) {
            return true;
        }
        if start.elapsed() >= wait {
            return false;
        }
        sleep(Duration::from_millis(50));
    }
}

/// Asks it to exit the way a user would; kills it only if it doesn't.
/// Returns whether it exited cleanly.
pub fn close(child: &mut Child) -> bool {
    let clean = imp::ask_to_exit(child) && exited(child, GRACE);
    if !clean {
        imp::kill_tree(child);
        let _ = child.wait();
    }
    clean
}

pub struct Guard(imp::Modes);

impl Guard {
    pub fn new() -> Guard {
        // Ctrl+C belongs to Claude; ccswap must not die from it.
        imp::survive_ctrl_c();
        Guard(imp::save())
    }

    pub fn restore(&self, dirty: bool) {
        imp::restore(&self.0);
        if dirty {
            reset_screen();
        }
    }
}

#[cfg(windows)]
mod imp {
    use super::exited;
    use std::process::{Child, Command, Stdio};
    use std::time::Duration;
    use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
    use windows_sys::Win32::System::Console::*;

    pub type Modes = Vec<(&'static str, u32)>;

    struct Console(HANDLE);
    impl Console {
        fn open(name: &str) -> Option<Console> {
            let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
            let handle = unsafe {
                CreateFileW(
                    name.as_ptr(),
                    GENERIC_READ | GENERIC_WRITE,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    std::ptr::null(),
                    OPEN_EXISTING,
                    0,
                    std::ptr::null_mut(),
                )
            };
            (handle != INVALID_HANDLE_VALUE).then_some(Console(handle))
        }
    }
    impl Drop for Console {
        fn drop(&mut self) {
            unsafe { CloseHandle(self.0) };
        }
    }

    // Our own handler, not SetConsoleCtrlHandler(NULL, TRUE): that state is
    // inherited, and Claude would go deaf to Ctrl+C.
    unsafe extern "system" fn swallow(event: u32) -> i32 {
        (event == CTRL_C_EVENT || event == CTRL_BREAK_EVENT) as i32
    }

    pub fn survive_ctrl_c() {
        unsafe { SetConsoleCtrlHandler(Some(swallow), 1) };
    }

    pub fn save() -> Modes {
        ["CONIN$", "CONOUT$"]
            .into_iter()
            .filter_map(|name| {
                let console = Console::open(name)?;
                let mut mode = 0;
                (unsafe { GetConsoleMode(console.0, &mut mode) } != 0).then_some((name, mode))
            })
            .collect()
    }

    pub fn restore(modes: &Modes) {
        for (name, mode) in modes {
            if let Some(console) = Console::open(name) {
                unsafe {
                    SetConsoleMode(console.0, *mode);
                    if *name == "CONIN$" {
                        FlushConsoleInputBuffer(console.0);
                    }
                }
            }
        }
    }

    fn press_ctrl_c() -> bool {
        let Some(console) = Console::open("CONIN$") else { return false };
        let key = |down: i32| INPUT_RECORD {
            EventType: KEY_EVENT as u16,
            Event: INPUT_RECORD_0 {
                KeyEvent: KEY_EVENT_RECORD {
                    bKeyDown: down,
                    wRepeatCount: 1,
                    wVirtualKeyCode: 0x43,
                    wVirtualScanCode: 0x2E,
                    uChar: KEY_EVENT_RECORD_0 { UnicodeChar: 3 },
                    dwControlKeyState: LEFT_CTRL_PRESSED,
                },
            },
        };
        let keys = [key(1), key(0)];
        let mut written = 0;
        unsafe { WriteConsoleInputW(console.0, keys.as_ptr(), 2, &mut written) != 0 && written == 2 }
    }

    /// The first Ctrl+C clears a draft; two in a row exit.
    pub fn ask_to_exit(child: &mut Child) -> bool {
        for _ in 0..4 {
            if !press_ctrl_c() {
                return false;
            }
            if exited(child, Duration::from_millis(300)) {
                break;
            }
        }
        true
    }

    pub fn kill_tree(child: &mut Child) {
        let _ = Command::new("taskkill")
            .args(["/PID", &child.id().to_string(), "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let _ = child.kill();
    }
}

#[cfg(unix)]
mod imp {
    use std::process::Child;

    pub type Modes = Option<libc::termios>;

    extern "C" fn swallow(_: libc::c_int) {}

    // An empty handler, not SIG_IGN, which Claude would inherit.
    pub fn survive_ctrl_c() {
        unsafe { libc::signal(libc::SIGINT, swallow as *const () as libc::sighandler_t) };
    }

    pub fn save() -> Modes {
        unsafe {
            let mut modes = std::mem::zeroed();
            (libc::tcgetattr(0, &mut modes) == 0).then_some(modes)
        }
    }

    pub fn restore(modes: &Modes) {
        if let Some(modes) = modes {
            unsafe { libc::tcsetattr(0, libc::TCSAFLUSH, modes) };
        }
    }

    pub fn ask_to_exit(child: &mut Child) -> bool {
        unsafe { libc::kill(child.id() as i32, libc::SIGTERM) == 0 }
    }

    pub fn kill_tree(child: &mut Child) {
        let _ = child.kill();
    }
}
