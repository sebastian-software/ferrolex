//! Results and findings of the commands.

use std::fmt;
use std::io::{self, Write as _};
use std::process::ExitCode;

use crate::args::OutputFormat;
use crate::error::CliError;

pub(crate) struct LineIndex {
    starts: Vec<usize>,
}

impl LineIndex {
    pub(crate) fn new(text: &str) -> Self {
        let mut starts = vec![0];
        starts.extend(
            text.bytes()
                .enumerate()
                .filter_map(|(offset, byte)| (byte == b'\n').then_some(offset + 1)),
        );
        Self { starts }
    }

    pub(crate) fn line_and_column(&self, text: &str, byte_offset: usize) -> (usize, usize) {
        let line_index = self.starts.partition_point(|start| *start <= byte_offset) - 1;
        let column = text[self.starts[line_index]..byte_offset].chars().count() + 1;
        (line_index + 1, column)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum RunOutcome {
    Success,
    Misspelled,
}

impl RunOutcome {
    pub(crate) fn exit_code(self) -> ExitCode {
        match self {
            Self::Success => ExitCode::SUCCESS,
            Self::Misspelled => ExitCode::from(1),
        }
    }
}

/// Writes findings to the standard output, or keeps them in memory. There can be many of
/// them, so they are collected and written together, at the latest after each file.
pub(crate) struct Report<W: io::Write = io::BufWriter<io::StdoutLock<'static>>> {
    output: W,
    pub(crate) format: OutputFormat,
}

impl Report {
    pub(crate) fn new(format: OutputFormat) -> Self {
        Self {
            output: io::BufWriter::new(io::stdout().lock()),
            format,
        }
    }
}

impl Report<Vec<u8>> {
    pub(crate) fn in_memory(format: OutputFormat) -> Self {
        Self {
            output: Vec::new(),
            format,
        }
    }
}

impl<W: io::Write> Report<W> {
    /// Adds everything that another report has kept in memory.
    pub(crate) fn append(&mut self, other: &Report<Vec<u8>>) -> Result<(), CliError> {
        self.output
            .write_all(&other.output)
            .map_err(CliError::WriteOutput)
    }

    pub(crate) fn write(&mut self, line: impl fmt::Display) -> Result<(), CliError> {
        writeln!(self.output, "{line}").map_err(CliError::WriteOutput)
    }

    pub(crate) fn flush(&mut self) -> Result<(), CliError> {
        self.output.flush().map_err(CliError::WriteOutput)
    }
}

/// Writes a single line to the standard output.
///
/// Unlike `println!`, it does not panic if nobody reads the output any more.
pub(crate) fn print_line(line: impl fmt::Display) -> Result<(), CliError> {
    writeln!(io::stdout(), "{line}").map_err(CliError::WriteOutput)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_columns_as_unicode_scalar_values() {
        let text = "Café\nStrasse";
        assert_eq!(LineIndex::new(text).line_and_column(text, 6), (2, 1));
    }
}
