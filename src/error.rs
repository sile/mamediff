/// The file a rejected input is dumped into, named when a command fails.
const INPUT_FILE: &str = ".mamediff.error.input";

/// The result type every fallible function in the crate returns.
pub type Result<T> = std::result::Result<T, Error>;

/// What went wrong, in the words the user reads.
///
/// Nothing here is handled: every `Result` in the crate ends at `main`, which
/// prints the message and exits. So the error keeps only the text, and the
/// variants that would let a caller tell one failure from another are not
/// here.
#[derive(Debug)]
pub struct Error(String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::new(format!("I/O error: {e}"))
    }
}

impl From<std::fmt::Error> for Error {
    fn from(e: std::fmt::Error) -> Self {
        Self::new(format!("failed to render the frame: {e}"))
    }
}

impl From<std::str::Utf8Error> for Error {
    fn from(e: std::str::Utf8Error) -> Self {
        Self::new(format!("invalid UTF-8 byte sequence: {e}"))
    }
}

impl From<std::string::FromUtf8Error> for Error {
    fn from(e: std::string::FromUtf8Error) -> Self {
        Self::from(e.utf8_error())
    }
}

impl Error {
    /// Builds an error from any message that can be shown to the user.
    pub fn new<T: std::fmt::Display>(message: T) -> Self {
        Self(message.to_string())
    }

    /// The error of a `git` command that ran and exited with a failure status,
    /// or that wrote to stderr while the caller asked to be told about that.
    ///
    /// A command that was given input names the file that input is written
    /// to, so that the failure can be reproduced by hand.
    pub fn execute(
        program: &str,
        args: &[&str],
        input: Option<&str>,
        output: &std::process::Output,
    ) -> Self {
        let args = args.join(" ");
        let stderr = String::from_utf8_lossy(&output.stderr);
        if input.is_some() {
            Self::new(format!(
                "Failed to execute `$ cat {INPUT_FILE} | {program} {args}`:\n{stderr}\n"
            ))
        } else {
            Self::new(format!(
                "Failed to execute `$ {program} {args}`:\n{stderr}\n"
            ))
        }
    }

    /// The error of a `git` command that could not be started at all.
    pub fn spawn(program: &str, args: &[&str], cause: &std::io::Error) -> Self {
        Self::new(format!(
            "Failed to execute `$ {program} {}`: {cause}",
            args.join(" ")
        ))
    }

    /// Writes the input that a failed `git` command rejected next to the
    /// repository root, so that the patch can be reproduced by hand. The name
    /// is the one `execute` shows in the message.
    pub fn dump_input(dir: &std::path::Path, input: &str) {
        let _ = std::fs::write(dir.join(INPUT_FILE), input);
    }
}
