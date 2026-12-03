//! An end-to-end harness that drives the real `mamediff` binary behind a PTY.
//!
//! The binary is launched as a child of a [`termnix::Session`], which owns the
//! PTY and an I/O-free terminal emulator. Keys are written through the
//! session's input queue and the rendered grid is read back from the emulator,
//! so the tests see the same bytes a real terminal would send and the same grid
//! a real terminal would show. This is the layout [kk] uses for its own e2e
//! tests.
//!
//! [kk]: https://github.com/sile/kk/blob/main/tests/e2e/mod.rs

#![allow(dead_code)]

use std::{
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};

/// How long a `wait_until` predicate may stay unsatisfied before the test fails.
const WAIT_TIMEOUT: Duration = Duration::from_secs(10);

/// A scratch directory inside the target tree, unique per test name.
///
/// Using the target directory keeps the working tree clean and avoids `/tmp`,
/// which is not reliably writable in every environment these tests run in.
pub fn scratch_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("e2e")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create scratch directory");
    dir
}

/// The path to the `mamediff` binary cargo built for this test run.
fn mamediff_binary() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_mamediff"))
}

/// Drives one `mamediff` child process behind a PTY.
pub struct MamediffHarness {
    session: termnix::Session,
    rows: u16,
    cols: u16,
}

impl MamediffHarness {
    /// Launches `mamediff` in `repo` at an 80x24 terminal.
    ///
    /// `extra_args` is passed on the command line, so a test can start with
    /// `--hide-legend`. `MAMEDIFF_HIDE_LEGEND` is dropped from the child's
    /// environment for the same reason kk's harness drops its own: a developer
    /// with it exported would otherwise start every test hidden.
    pub fn open(repo: &Path, extra_args: &[&str]) -> Self {
        let mut command = Command::new(mamediff_binary());
        command.env_remove("MAMEDIFF_HIDE_LEGEND");
        command.args(extra_args);
        command.current_dir(repo);

        let rows = 24;
        let cols = 80;
        let session = termnix::Session::new(&mut command, size(rows, cols))
            .expect("failed to start the mamediff binary behind a PTY");
        let mut harness = Self {
            session,
            rows,
            cols,
        };
        harness.wait_until_ready();
        harness
    }

    /// Pumps until the first frame has been painted.
    ///
    /// Readiness is the unstaged-changes row, which every frame draws whatever
    /// the legend is set to.
    pub fn wait_until_ready(&mut self) {
        self.wait_until("the first frame", |h| h.screen_contains("Unstaged changes"));
    }

    /// Sends a plain character key with no modifiers.
    pub fn send_char(&mut self, ch: char) {
        let event = termnix::KeyEvent {
            code: termnix::KeyCode::Char(ch),
            modifiers: termnix::Modifiers::new(),
        };
        self.session
            .enqueue_input(termnix::Input::Key(event))
            .expect("failed to enqueue a key event");
    }

    /// Reads the visible grid back as one trimmed string per row.
    ///
    /// Scrollback is included ahead of the visible screen.
    pub fn screen_rows(&self) -> Vec<String> {
        let state = self.session.terminal_state();
        let mut rows = Vec::new();
        for line in state.scrollback_lines() {
            rows.push(line_text(line.cells()));
        }
        for row in 0..self.rows {
            let mut cells = Vec::with_capacity(self.cols as usize);
            for col in 0..self.cols {
                let cell = state
                    .cell(termnix::Position { row, col })
                    .expect("cell within the emulator grid");
                cells.push(cell);
            }
            rows.push(line_text(&cells));
        }
        rows
    }

    /// The visible grid, one string per row, without scrollback.
    pub fn visible_rows(&self) -> Vec<String> {
        let mut all = self.screen_rows();
        let visible = all.len() - self.rows as usize;
        all.split_off(visible)
    }

    /// Whether any visible row contains `needle`.
    pub fn screen_contains(&self, needle: &str) -> bool {
        self.screen_rows().iter().any(|r| r.contains(needle))
    }

    /// The whole visible screen as one string.
    pub fn screen_text(&self) -> String {
        self.visible_rows().join("\n")
    }

    /// Pumps the session until `pred` holds, or panics after `WAIT_TIMEOUT`.
    pub fn wait_until<F>(&mut self, what: &str, pred: F)
    where
        F: Fn(&MamediffHarness) -> bool,
    {
        let deadline = Instant::now() + WAIT_TIMEOUT;
        loop {
            self.pump();
            if pred(self) {
                return;
            }
            if Instant::now() >= deadline {
                panic!(
                    "timed out waiting for: {what}\nscreen:\n{}",
                    self.screen_text()
                );
            }
            self.poll_once(deadline);
        }
    }

    /// Waits until the visible screen shows `needle`, printing the grid on failure.
    pub fn wait_for_text(&mut self, needle: &str) {
        self.wait_until(needle, |h| h.screen_contains(needle));
    }

    /// Waits until the visible screen no longer shows `needle`.
    pub fn wait_until_absent(&mut self, needle: &str) {
        self.wait_until(&format!("`{needle}` to go away"), |h| {
            !h.screen_contains(needle)
        });
    }

    /// Sends `C-c` and waits for the child to exit.
    pub fn quit(&mut self) -> std::process::ExitStatus {
        let event = termnix::KeyEvent {
            code: termnix::KeyCode::Char('c'),
            modifiers: termnix::Modifiers::new().ctrl(),
        };
        self.session
            .enqueue_input(termnix::Input::Key(event))
            .expect("failed to enqueue a key event");

        let deadline = Instant::now() + WAIT_TIMEOUT;
        loop {
            self.pump();
            if let Some(status) = self.session.exit_status()
                && (self.session.status() == termnix::SessionStatus::Eof
                    || (self.session.fd().is_none() && !self.session.needs_pump()))
            {
                return status;
            }
            let _ = self.session.try_wait();
            if Instant::now() >= deadline {
                panic!(
                    "timed out waiting for mamediff to exit\nscreen:\n{}",
                    self.screen_text()
                );
            }
            self.poll_once(deadline);
        }
    }

    fn pump(&mut self) {
        self.session
            .pump_io(termnix::PumpBudget::default())
            .expect("pump_io failed");
        let mut budget = 64;
        while self.session.needs_pump() && budget > 0 {
            self.session
                .pump_io(termnix::PumpBudget::default())
                .expect("pump_io failed");
            budget -= 1;
        }
    }

    fn poll_once(&mut self, deadline: Instant) {
        if self.session.needs_pump() {
            return;
        }
        let Some(fd) = self.session.fd() else {
            return;
        };
        let interests = self.session.interests();
        let mut events = 0;
        if interests.readable {
            events |= libc::POLLIN;
        }
        if interests.writable {
            events |= libc::POLLOUT;
        }
        if events == 0 {
            return;
        }
        let timeout = poll_timeout_ms(deadline);
        let mut pollfd = libc::pollfd {
            fd: fd as libc::c_int,
            events,
            revents: 0,
        };
        let rc = unsafe { libc::poll(&mut pollfd, 1, timeout) };
        if rc < 0 {
            let err = std::io::Error::last_os_error();
            if err.kind() != std::io::ErrorKind::Interrupted {
                panic!("poll failed: {err}");
            }
        }
    }
}

impl Drop for MamediffHarness {
    fn drop(&mut self) {
        self.session.close();
    }
}

/// Renders one row of cells as a string, dropping wide-character padding.
fn line_text(cells: &[termnix::Cell]) -> String {
    let mut line = String::new();
    for cell in cells {
        if cell.width == 0 {
            continue;
        }
        line.push(cell.ch);
    }
    line.trim_end().to_string()
}

fn size(rows: u16, cols: u16) -> termnix::Size {
    termnix::Size {
        rows: std::num::NonZeroU16::new(rows).expect("rows must be non-zero"),
        cols: std::num::NonZeroU16::new(cols).expect("cols must be non-zero"),
    }
}

fn poll_timeout_ms(deadline: Instant) -> libc::c_int {
    let now = Instant::now();
    if now >= deadline {
        return 0;
    }
    let ms = deadline.duration_since(now).as_millis();
    libc::c_int::try_from(ms).unwrap_or(libc::c_int::MAX).max(0)
}

/// Creates a Git repository in `dir` with one committed file and one unstaged
/// change to it, then returns `dir`.
pub fn repo_with_an_unstaged_change(name: &str) -> PathBuf {
    let dir = scratch_dir(name);
    let run = |args: &[&str]| {
        let status = Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(args)
            .current_dir(&dir)
            .status()
            .expect("run git");
        assert!(status.success(), "git {args:?} failed");
    };
    run(&["init", "-q"]);
    std::fs::write(dir.join("a.txt"), "hi\n").expect("write a.txt");
    run(&["add", "a.txt"]);
    run(&["commit", "-qm", "init"]);
    std::fs::write(dir.join("a.txt"), "hi\nbye\n").expect("append to a.txt");
    dir
}
