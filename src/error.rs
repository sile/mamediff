pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug)]
pub enum Error {
    Message(String),
    FailedToExecute {
        program: String,
        args: Vec<String>,
        input: Option<String>,
        cause: Option<std::io::Error>,
        stderr: Option<String>,
    },
    Io(std::io::Error),
    InvalidNumber(String),
    InvalidUtf8,
}

impl Error {
    pub fn new(message: impl Into<String>) -> Self {
        Self::Message(message.into())
    }

    /// The failed command names what it is when shown: a command that could not
    /// be started, or one that ran and exited with a failure status.
    pub fn execute(
        program: impl Into<String>,
        args: &[impl AsRef<str>],
        input: Option<&str>,
        output: &std::process::Output,
    ) -> Self {
        Self::FailedToExecute {
            program: program.into(),
            args: args.iter().map(|a| a.as_ref().to_owned()).collect(),
            input: input.map(str::to_owned),
            cause: None,
            stderr: Some(String::from_utf8_lossy(&output.stderr).into_owned()),
        }
    }

    pub fn spawn(
        program: impl Into<String>,
        args: &[impl AsRef<str>],
        cause: std::io::Error,
    ) -> Self {
        Self::FailedToExecute {
            program: program.into(),
            args: args.iter().map(|a| a.as_ref().to_owned()).collect(),
            input: None,
            cause: Some(cause),
            stderr: None,
        }
    }

    pub fn unexpected_event(event: &impl std::fmt::Debug) -> Self {
        Self::new(format!("unexpected event: {event:?}"))
    }

    /// Writes the input that a failed `git` command rejected next to the
    /// repository root, so that the patch can be reproduced by hand. The input
    /// is kept in the error for this one purpose.
    pub fn dump_input(&self, dir: &std::path::Path) {
        if let Self::FailedToExecute {
            input: Some(input), ..
        } = self
        {
            let _ = std::fs::write(dir.join(".mamediff.error.input"), input);
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Message(message) => write!(f, "{message}"),
            Self::FailedToExecute {
                program,
                args,
                input: None,
                cause: Some(cause),
                ..
            } => write!(
                f,
                "Failed to execute `$ {} {}`: {cause}",
                program,
                args.join(" ")
            ),
            Self::FailedToExecute {
                program,
                args,
                input: None,
                stderr: Some(stderr),
                ..
            } => write!(
                f,
                "Failed to execute `$ {} {}`:\n{stderr}\n",
                program,
                args.join(" ")
            ),
            Self::FailedToExecute {
                program,
                args,
                input: Some(_),
                stderr,
                ..
            } => write!(
                f,
                "Failed to execute `$ cat .mamediff.error.input | {} {}`:\n{}\n",
                program,
                args.join(" "),
                stderr.as_deref().unwrap_or_default()
            ),
            Self::FailedToExecute { program, args, .. } => {
                write!(f, "Failed to execute `$ {} {}`", program, args.join(" "))
            }
            Self::Io(e) => write!(f, "I/O error: {e}"),
            Self::InvalidNumber(number) => write!(f, "invalid number {number:?}"),
            Self::InvalidUtf8 => write!(f, "invalid UTF-8 byte sequence"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            Self::FailedToExecute { cause: Some(e), .. } => Some(e),
            _ => None,
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<std::fmt::Error> for Error {
    fn from(e: std::fmt::Error) -> Self {
        Self::new(format!("failed to render the frame: {e}"))
    }
}

impl From<std::str::Utf8Error> for Error {
    fn from(_: std::str::Utf8Error) -> Self {
        Self::InvalidUtf8
    }
}

impl From<std::string::FromUtf8Error> for Error {
    fn from(_: std::string::FromUtf8Error) -> Self {
        Self::InvalidUtf8
    }
}
