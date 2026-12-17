use serde::{de::Error as DeError, ser::Error as SerError};
use std::{
    error::Error as StdError,
    fmt::{Display, Formatter, Result as FmtResult, Write as _},
    io::Error as IoError,
};

/// A 1-based source location (line and column) plus 0-based byte offset.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Position {
    pub line: usize,
    pub col: usize,
    pub offset: usize,
}

impl Position {
    #[must_use]
    pub const fn new(line: usize, col: usize, offset: usize) -> Self {
        Self { line, col, offset }
    }

    #[must_use]
    pub const fn start() -> Self {
        Self {
            line: 1,
            col: 1,
            offset: 0,
        }
    }
}

impl Display for Position {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "{}:{}", self.line, self.col)
    }
}

/// Half-open source span `[start, end)`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Span {
    pub start: Position,
    pub end: Position,
}

impl Span {
    #[must_use]
    pub const fn new(start: Position, end: Position) -> Self {
        Self { start, end }
    }

    #[must_use]
    pub const fn point(position: Position) -> Self {
        Self {
            start: position,
            end: position,
        }
    }

    #[must_use]
    pub const fn merge(self, other: Self) -> Self {
        Self {
            start: self.start,
            end: other.end,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ErrorKind {
    Lex,
    Parse,
    Merge,
    Serde,
    Io,
}

impl Display for ErrorKind {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        let label = match self {
            Self::Lex => "lex error",
            Self::Parse => "parse error",
            Self::Merge => "merge error",
            Self::Serde => "serde error",
            Self::Io => "io error",
        };

        f.write_str(label)
    }
}

/// A lex, parse, merge, serialization/deserialization, or I/O error.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Error {
    kind: ErrorKind,
    span: Option<Span>,
    message: String,
}

impl Error {
    #[must_use]
    pub fn new(kind: ErrorKind, span: Option<Span>, message: impl Into<String>) -> Self {
        Self {
            kind,
            span,
            message: message.into(),
        }
    }

    #[must_use]
    pub fn lex(span: Span, message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Lex, Some(span), message)
    }

    #[must_use]
    pub fn parse(span: Span, message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Parse, Some(span), message)
    }

    #[must_use]
    pub fn merge(span: Span, message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Merge, Some(span), message)
    }

    #[must_use]
    pub fn serde(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Serde, None, message)
    }

    #[must_use]
    pub fn io(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Io, None, message)
    }

    #[must_use]
    pub const fn kind(&self) -> ErrorKind {
        self.kind
    }

    #[must_use]
    pub const fn span(&self) -> Option<Span> {
        self.span
    }

    #[must_use]
    pub const fn message(&self) -> &str {
        self.message.as_str()
    }

    /// Formats the error together with the offending source line and a caret marker when span information is present.
    #[must_use]
    pub fn render_with_source(&self, source_name: Option<&str>, source: &str) -> String {
        let prefix = source_name.map_or_else(String::new, |name| format!("{name}:"));

        let Some(span) = self.span else {
            return format!("{prefix}{}: {}", self.kind, self.message);
        };

        let normalized = source.replace("\r\n", "\n");
        let line_idx = span.start.line.saturating_sub(1);
        let mut out = format!("{prefix}{}: {}: {}", span.start, self.kind, self.message);

        if let Some(line_text) = normalized.split('\n').nth(line_idx) {
            let line_num = span.start.line.to_string();
            let gutter = " ".repeat(line_num.len());
            let caret_offset = span.start.col.saturating_sub(1);
            let caret_width = if span.start.line == span.end.line && span.end.col > span.start.col {
                span.end.col - span.start.col
            } else {
                1
            };
            let padding = " ".repeat(caret_offset);
            let carets = "^".repeat(caret_width);

            let _ = write!(
                out,
                "\n{gutter} |\n{line_num} | {line_text}\n{gutter} | {padding}{carets}"
            );
        }

        out
    }
}

impl Display for Error {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        if let Some(span) = self.span {
            write!(f, "{} at {}: {}", self.kind, span.start, self.message)
        } else {
            write!(f, "{}: {}", self.kind, self.message)
        }
    }
}

impl StdError for Error {}

impl From<IoError> for Error {
    fn from(error: IoError) -> Self {
        Self::io(error.to_string())
    }
}

impl DeError for Error {
    fn custom<T: Display>(msg: T) -> Self {
        Self::serde(msg.to_string())
    }
}

impl SerError for Error {
    fn custom<T: Display>(msg: T) -> Self {
        Self::serde(msg.to_string())
    }
}
