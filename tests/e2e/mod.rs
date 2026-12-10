//! An end-to-end harness that drives the real `mamediff` binary behind a PTY.
//!
//! The binary is launched as a child of a [`termnix::Session`], which owns the
//! PTY and an I/O-free terminal emulator. Keys are written through the
//! session's input queue and the rendered grid is read back from the emulator,
//! so the tests see the same bytes a real terminal would send and the same grid
//! a real terminal would show.
//!
//! Mouse input goes through the session's `Input::Mouse`, so the bytes mamediff
//! reads are the ones termnix encodes from the modes the child asked for. That
//! is the path a developer runs, and it is the path that catches an encoder and
//! a decoder that disagree.

// Each test binary includes this module and uses the part of it that its own
// tests need, so the rest is dead code in that binary alone.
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
fn scratch_dir(name: &str) -> PathBuf {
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
    /// environment so that a developer who has it exported does not start every
    /// test with the legend hidden.
    pub fn open(repo: &Path, extra_args: &[&str]) -> Self {
        Self::open_after(repo, extra_args, || {})
    }

    /// Launches `mamediff` in `repo` at an 80x24 terminal, running `before`
    /// while the child has done nothing yet.
    ///
    /// The child is put behind the PTY and `before` runs before the session is
    /// pumped, so nothing it writes has been read by the program: a test that
    /// changes the repository before it is read has to change it here, or the
    /// change races the read it means to leave alone.
    pub fn open_after<F>(repo: &Path, extra_args: &[&str], before: F) -> Self
    where
        F: FnOnce(),
    {
        let mut command = Command::new(mamediff_binary());
        command.env_remove("MAMEDIFF_HIDE_LEGEND");
        command.args(extra_args);
        command.current_dir(repo);

        let rows = 24;
        let cols = 80;
        let session = termnix::Session::new(&mut command, size(rows, cols))
            .expect("failed to start the mamediff binary behind a PTY");
        before();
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
    /// the legend is set to, and the wheel-enabled terminal only answers once
    /// the event loop is running and the mouse mode has been written, so a
    /// test can send a wheel report as soon as this returns.
    pub fn wait_until_ready(&mut self) {
        self.wait_until("the first frame", |h| {
            h.screen_contains("Unstaged changes") && mouse_reporting_on(h)
        });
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

    /// Sends a `TAB`, which widens the node the cursor is on.
    pub fn send_tab(&mut self) {
        let event = termnix::KeyEvent {
            code: termnix::KeyCode::Tab,
            modifiers: termnix::Modifiers::new(),
        };
        self.session
            .enqueue_input(termnix::Input::Key(event))
            .expect("failed to enqueue a key event");
    }

    /// Sends `ch` with control held, the way a terminal sends `C-x`.
    pub fn send_ctrl(&mut self, ch: char) {
        let event = termnix::KeyEvent {
            code: termnix::KeyCode::Char(ch),
            modifiers: termnix::Modifiers::new().ctrl(),
        };
        self.session
            .enqueue_input(termnix::Input::Key(event))
            .expect("failed to enqueue a key event");
    }

    /// Sends one wheel notch up, at the top-left cell.
    pub fn scroll_up(&mut self) {
        self.send_wheel(termnix::MouseButton::WheelUp);
    }

    /// Sends one wheel notch down, at the top-left cell.
    pub fn scroll_down(&mut self) {
        self.send_wheel(termnix::MouseButton::WheelDown);
    }

    /// Sends a left press at `row`/`col`.
    pub fn click(&mut self, row: u16, col: u16) {
        self.send_mouse(
            termnix::MouseEventKind::Press(termnix::MouseButton::Left),
            row,
            col,
        );
    }

    fn send_wheel(&mut self, button: termnix::MouseButton) {
        self.send_mouse(termnix::MouseEventKind::Press(button), 0, 0);
    }

    /// Enqueues one mouse event at `row`/`col`.
    ///
    /// A real terminal only sends a report once the child has asked for them,
    /// and termnix's emulator turns a report into bytes only while it has seen
    /// the request, so this waits for the mode before enqueuing rather than
    /// letting the event vanish silently. It then waits for the write queue to
    /// drain: the next step of a test is usually to wait for the frame the
    /// event causes, and an event still in the harness's queue is not one
    /// mamediff has read yet.
    fn send_mouse(&mut self, kind: termnix::MouseEventKind, row: u16, col: u16) {
        self.wait_until("mouse reporting to be on", mouse_reporting_on);
        let event = termnix::MouseEvent {
            kind,
            position: termnix::Position { row, col },
            modifiers: termnix::Modifiers::new(),
        };
        self.session
            .enqueue_input(termnix::Input::Mouse(event))
            .expect("failed to enqueue a mouse event");
        while self.session.write_queue_len() > 0 {
            self.pump();
            self.poll_once(Instant::now() + Duration::from_millis(10));
        }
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

    /// Pumps the session for `duration`, whether or not anything changes.
    ///
    /// A test that asserts something did *not* happen has nothing to wait for,
    /// so it waits this long instead: long enough for a frame the child did
    /// paint to have reached the emulator.
    pub fn settle(&mut self, duration: Duration) {
        let deadline = Instant::now() + duration;
        while Instant::now() < deadline {
            self.pump();
            self.poll_once(deadline);
        }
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
        self.wait_for_exit()
    }

    /// Pumps the session until the child exits, and returns its status.
    ///
    /// A child that ends on its own -- a failure no key asked for -- is waited
    /// for this way, without a key to send first.
    pub fn wait_for_exit(&mut self) -> std::process::ExitStatus {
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

/// Whether mamediff has asked the terminal to report the mouse.
fn mouse_reporting_on(h: &MamediffHarness) -> bool {
    h.session.terminal_state().modes().mouse.is_active()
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

/// Creates a Git repository with `files` files, each `lines` lines long and
/// each with one appended line left unstaged, then returns `dir`.
///
/// The files are named `f01.txt`, `f02.txt`, ... so that a test can tell which
/// file a row belongs to by its name.
pub fn repo_with_many_unstaged_changes(name: &str, files: usize, lines: usize) -> PathBuf {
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
    for i in 1..=files {
        let text: String = (1..=lines).map(|n| format!("f{i:02} line{n}\n")).collect();
        std::fs::write(dir.join(format!("f{i:02}.txt")), text).expect("write a file");
    }
    run(&["add", "."]);
    run(&["commit", "-qm", "init"]);
    for i in 1..=files {
        let path = dir.join(format!("f{i:02}.txt"));
        let mut text = std::fs::read_to_string(&path).expect("read a file");
        text.push_str(&format!("f{i:02} appended\n"));
        std::fs::write(&path, text).expect("append to a file");
    }
    dir
}

/// Creates a Git repository in `name` whose one file is left conflicted.
///
/// Two branches change the same line, and the merge that brings the second in
/// fails: `git diff` then describes the file with a combined diff, and the
/// index holds an unmerged entry.
pub fn repo_with_a_conflict(name: &str) -> PathBuf {
    let dir = scratch_dir(name);
    let run = |args: &[&str]| {
        Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(args)
            .current_dir(&dir)
            .output()
            .expect("run git")
    };
    let ok = |args: &[&str]| {
        let output = run(args);
        assert!(
            output.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    };

    ok(&["init", "-q", "-b", "main", "."]);
    std::fs::write(dir.join("conflicted.txt"), "one\ntwo\n").expect("write a file");
    std::fs::write(dir.join("plain.txt"), "plain\n").expect("write a file");
    ok(&["add", "conflicted.txt", "plain.txt"]);
    ok(&["commit", "-qm", "init"]);

    ok(&["checkout", "-qb", "other"]);
    std::fs::write(dir.join("conflicted.txt"), "one\nOTHER\n").expect("write a file");
    ok(&["commit", "-qam", "other"]);

    ok(&["checkout", "-q", "main"]);
    std::fs::write(dir.join("conflicted.txt"), "one\nMINE\n").expect("write a file");
    ok(&["commit", "-qam", "mine"]);

    // The merge is expected to fail, which is what leaves the file conflicted.
    let _ = run(&["merge", "other"]);

    // A second file with a plain change, so a test can see that the files
    // around the conflicted one are still read and still stage. It is written
    // and committed before the merge, since `git commit` refuses while a file
    // is unmerged.
    let mut text = std::fs::read_to_string(dir.join("plain.txt")).expect("read a file");
    text.push_str("appended\n");
    std::fs::write(dir.join("plain.txt"), text).expect("write a file");
    dir
}

/// Creates a Git repository in `dir` with one committed file and one unstaged
/// change to it, then returns `dir`.
pub fn repo_with_an_unstaged_change(name: &str) -> PathBuf {
    let dir = scratch_dir(name);
    let status = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&dir)
        .status()
        .expect("run git init");
    assert!(status.success(), "git init failed");

    std::fs::write(dir.join("a.txt"), "one\ntwo\n").expect("write a file");
    let status = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(["add", "a.txt"])
        .current_dir(&dir)
        .status()
        .expect("run git add");
    assert!(status.success(), "git add failed");
    let status = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(["commit", "-qm", "init"])
        .current_dir(&dir)
        .status()
        .expect("run git commit");
    assert!(status.success(), "git commit failed");

    std::fs::write(dir.join("a.txt"), "one\ntwo\nthree\n").expect("write a file");
    dir
}
