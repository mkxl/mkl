use crate::value::{Map, Value};
use std::fmt::Write as _;

const INDENT_WIDTH: usize = 2;
const INLINE_LIST_MAX_WIDTH: usize = 80;

/// Renders a [`Value`] into canonical `.mkl` format.
///
/// Empty root maps render as an empty string.
#[must_use]
pub fn format_value(value: &Value) -> String {
    let mut out = String::new();

    match value {
        Value::Map(map) => write_block_map(&mut out, map, 0),
        Value::List(items) if !items.is_empty() => {
            if let Some(inline) = try_format_inline_list(items) {
                out.push_str(inline.as_str());
                out.push('\n');
            } else {
                write_block_list(&mut out, items, 0);
            }
        }
        other => {
            write_flow_value(&mut out, other, 0);
            out.push('\n');
        }
    }

    out
}

fn write_block_map(out: &mut String, map: &Map, indent: usize) {
    for (key, value) in map {
        write_indent(out, indent);
        write_collapsed_entry(out, key, value, indent);
    }
}

fn write_collapsed_entry(out: &mut String, first_key: &str, value: &Value, indent: usize) {
    let mut keys = vec![first_key];
    let mut current = value;

    while let Value::Map(child_map) = current
        && child_map.len() == 1
        && let Some((next_key, next_val)) = child_map.first()
    {
        keys.push(next_key.as_str());
        current = next_val;
    }

    for (idx, key) in keys.iter().enumerate() {
        if idx > 0 {
            out.push('.');
        }
        write_key(out, key);
    }

    out.push(':');

    match current {
        Value::Map(child_map) if !child_map.is_empty() => {
            out.push('\n');
            write_block_map(out, child_map, indent + INDENT_WIDTH);
        }
        Value::List(items) if !items.is_empty() => {
            if let Some(inline) = try_format_inline_list(items) {
                out.push(' ');
                out.push_str(inline.as_str());
                out.push('\n');
            } else {
                out.push('\n');
                write_block_list(out, items, indent + INDENT_WIDTH);
            }
        }
        other => {
            out.push(' ');
            write_flow_value(out, other, indent);
            out.push('\n');
        }
    }
}

fn write_block_list(out: &mut String, items: &[Value], indent: usize) {
    for item in items {
        write_indent(out, indent);
        out.push('-');

        match item {
            Value::Map(map) if !map.is_empty() => {
                out.push(' ');
                let item_indent = indent + INDENT_WIDTH;
                let mut iter = map.iter();

                if let Some((first_key, first_val)) = iter.next() {
                    write_collapsed_entry(out, first_key, first_val, item_indent);
                }

                for (key, val) in iter {
                    write_indent(out, item_indent);
                    write_collapsed_entry(out, key, val, item_indent);
                }
            }
            Value::List(inner) if !inner.is_empty() => {
                if let Some(inline) = try_format_inline_list(inner) {
                    out.push(' ');
                    out.push_str(inline.as_str());
                    out.push('\n');
                } else {
                    out.push('\n');
                    write_block_list(out, inner, indent + INDENT_WIDTH);
                }
            }
            other => {
                out.push(' ');
                write_flow_value(out, other, indent);
                out.push('\n');
            }
        }
    }
}

fn try_format_inline_list(items: &[Value]) -> Option<String> {
    if items.is_empty() {
        return Some("[]".to_owned());
    }

    let mut buf = String::from("[");

    for (idx, item) in items.iter().enumerate() {
        if idx > 0 {
            buf.push_str(", ");
        }

        match item {
            Value::Null | Value::Bool(_) | Value::Number(_) => {
                write_flow_value(&mut buf, item, 0);
            }
            Value::String(string) if !string.contains('\n') => {
                write_quoted_string(&mut buf, string);
            }
            _ => return None,
        }

        if buf.len() > INLINE_LIST_MAX_WIDTH {
            return None;
        }
    }

    buf.push(']');
    Some(buf)
}

fn write_flow_value(out: &mut String, value: &Value, indent: usize) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Number(number) => {
            let _ = write!(out, "{number}");
        }
        Value::String(string) => {
            if should_use_indented_string(string) {
                write_indented_string(out, string, indent);
            } else {
                write_quoted_string(out, string);
            }
        }
        Value::List(items) => {
            out.push('[');
            for (idx, item) in items.iter().enumerate() {
                if idx > 0 {
                    out.push_str(", ");
                }
                write_flow_value(out, item, indent);
            }
            out.push(']');
        }
        Value::Map(map) => {
            if map.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push_str("{ ");
            for (idx, (key, val)) in map.iter().enumerate() {
                if idx > 0 {
                    out.push_str(", ");
                }
                write_key(out, key);
                out.push_str(": ");
                write_flow_value(out, val, indent);
            }
            out.push_str(" }");
        }
    }
}

fn should_use_indented_string(string: &str) -> bool {
    if !string.contains('\n') {
        return false;
    }

    if string.chars().any(|ch| (ch as u32) < 0x20 && ch != '\n' && ch != '\t') {
        return false;
    }

    let body = string.strip_suffix('\n').unwrap_or(string);
    let has_unindented_content = body.split('\n').any(|line| !line.is_empty() && !line.starts_with(' '));
    let has_spaces_only_line = body
        .split('\n')
        .any(|line| !line.is_empty() && line.bytes().all(|b| b == b' '));

    has_unindented_content && !has_spaces_only_line
}

fn write_indented_string(out: &mut String, string: &str, indent: usize) {
    let body_indent = indent + INDENT_WIDTH;
    let has_trailing_newline = string.ends_with('\n');
    let body = string.strip_suffix('\n').unwrap_or(string);

    out.push_str("''\n");

    let lines: Vec<&str> = body.split('\n').collect();
    for (idx, line) in lines.iter().enumerate() {
        let is_last = idx + 1 == lines.len();

        if !line.is_empty() {
            write_indent(out, body_indent);
            write_indented_string_line(out, line, is_last && !has_trailing_newline);
        }

        if !is_last || has_trailing_newline {
            out.push('\n');
        }
    }

    if has_trailing_newline {
        write_indent(out, indent);
    }
    out.push_str("''");
}

fn write_indented_string_line(out: &mut String, line: &str, ends_before_close: bool) {
    let mut chars = line.chars().peekable();

    while let Some(ch) = chars.next() {
        if ch == '\'' && chars.peek() == Some(&'\'') {
            chars.next();
            out.push_str("'''");
        } else if ch == '\'' && ends_before_close && chars.peek().is_none() {
            out.push_str("''\\'");
        } else {
            out.push(ch);
        }
    }
}

fn write_key(out: &mut String, key: &str) {
    if is_valid_bare_key(key) {
        out.push_str(key);
    } else {
        write_quoted_string(out, key);
    }
}

fn is_valid_bare_key(key: &str) -> bool {
    let mut chars = key.chars();
    let Some(first) = chars.next() else {
        return false;
    };

    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
}

fn write_quoted_string(out: &mut String, string: &str) {
    out.push('"');

    for ch in string.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }

    out.push('"');
}

fn write_indent(out: &mut String, spaces: usize) {
    for _ in 0..spaces {
        out.push(' ');
    }
}
