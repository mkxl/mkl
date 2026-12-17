mod de;
mod error;
mod format;
mod lexer;
mod macros;
mod parser;
mod ser;
mod value;

#[doc(hidden)]
pub use crate::macros::__private;
pub use crate::{
    de::{from_reader, from_slice, from_str, from_value, from_value_ref},
    error::{Error, ErrorKind, Position, Span},
    format::format_value,
    parser::parse_str,
    ser::{to_string, to_value, to_vec, to_writer},
    value::{Map, Number, Value},
};
use std::io::Read;

/// Parses MKL text from a reader into a [`Value`].
pub fn parse_reader<R: Read>(mut reader: R) -> Result<Value, Error> {
    let mut source = String::new();
    reader.read_to_string(&mut source)?;

    parse_str(source.as_str())
}

/// Parses MKL text and formats it into canonical `.mkl` text.
pub fn format_str(input: &str) -> Result<String, Error> {
    let value = parse_str(input)?;

    Ok(format_value(&value))
}
