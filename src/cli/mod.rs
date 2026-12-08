//! Command-line subcommand definitions and execution handlers.

pub mod cancel;
pub mod health;
pub mod list;
pub mod run;
pub mod status;

/// Output rendering format supported by CLI subcommands (`json` or `text`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
#[allow(missing_docs)] // Variant doc comments cause clap to expand `--help` into multi-line long format.
pub enum OutputFormat {
    Json,
    Text,
}

/// Process exit codes returned by `acp-lite` CLI commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ExitCode {
    /// Command succeeded.
    Success = 0,
    /// General runtime error (spawn failure, non-zero engine exit, or health check failure).
    GeneralError = 1,
    /// Invalid CLI arguments or usage.
    UsageError = 2,
    /// Engine execution exceeded its configured timeout.
    Timeout = 3,
    /// Target working directory or session was not found.
    NotFound = 4,
}

impl ExitCode {
    /// Returns the numeric exit status code.
    #[must_use]
    pub const fn code(self) -> i32 {
        self as i32
    }
}

impl From<ExitCode> for std::process::ExitCode {
    fn from(value: ExitCode) -> Self {
        Self::from(value as u8)
    }
}
