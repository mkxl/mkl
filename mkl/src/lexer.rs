use crate::{
    error::{Error, Position, Span},
    value::Number,
};
use std::borrow::Cow;

#[derive(Clone, Debug, PartialEq)]
pub enum TokenKind<'de> {
    Ident(Cow<'de, str>),
    String(Cow<'de, str>),
    IndentedString(Cow<'de, str>),
    Number(Number),
    Colon,
    Dot,
    Dash,
    Comma,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Newline,
    Eof,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Token<'de> {
    pub kind: TokenKind<'de>,
    pub span: Span,
}

impl<'de> Token<'de> {
    pub const fn new(kind: TokenKind<'de>, span: Span) -> Self {
        Self { kind, span }
    }
}

pub fn tokenize(input: &str) -> Result<Vec<Token<'_>>, Error> {
    let mut lexer = Lexer::new(input);

    lexer.lex_all()
}

struct Lexer<'de> {
    src: &'de str,
    pos: Position,
    at_line_start: bool,
    flow_depth: usize,
    tokens: Vec<Token<'de>>,
}

impl<'de> Lexer<'de> {
    const fn new(src: &'de str) -> Self {
        Self {
            src,
            pos: Position::start(),
            at_line_start: true,
            flow_depth: 0,
            tokens: Vec::new(),
        }
    }

    fn remaining(&self) -> &'de str {
        &self.src[self.pos.offset..]
    }

    fn peek(&self) -> Option<char> {
        self.remaining().chars().next()
    }

    fn peek_nth(&self, n: usize) -> Option<char> {
        self.remaining().chars().nth(n)
    }

    fn bump(&mut self) -> Option<char> {
        let ch = self.peek()?;

        self.pos.offset += ch.len_utf8();

        if ch == '\n' {
            self.pos.line += 1;
            self.pos.col = 1;
        } else {
            self.pos.col += 1;
        }

        Some(ch)
    }

    fn push_token(&mut self, kind: TokenKind<'de>, span: Span) {
        self.tokens.push(Token::new(kind, span));
    }

    fn emit_newline(&mut self, span: Span) {
        let should_emit = self
            .tokens
            .last()
            .is_some_and(|token| !matches!(token.kind, TokenKind::Newline));

        if should_emit {
            self.push_token(TokenKind::Newline, span);
        }
    }

    fn skip_comment(&mut self) {
        while let Some(ch) = self.peek() {
            if matches!(ch, '\n' | '\r') {
                break;
            }
            self.bump();
        }
    }

    fn skip_horizontal_whitespace(&mut self) -> Result<(), Error> {
        while let Some(ch) = self.peek() {
            match ch {
                ' ' => {
                    self.bump();
                }
                '\t' => {
                    if self.at_line_start && self.flow_depth == 0 {
                        let start = self.pos;
                        self.bump();
                        return Err(Error::lex(
                            Span::new(start, self.pos),
                            "tabs are not allowed for indentation",
                        ));
                    }
                    self.bump();
                }
                _ => break,
            }
        }

        Ok(())
    }

    fn lex_all(&mut self) -> Result<Vec<Token<'de>>, Error> {
        while let Some(ch) = self.peek() {
            match ch {
                ' ' | '\t' => self.skip_horizontal_whitespace()?,
                '#' => self.skip_comment(),
                '\n' => {
                    let start = self.pos;
                    self.bump();
                    self.emit_newline(Span::new(start, self.pos));
                    self.at_line_start = true;
                }
                '\r' => {
                    let start = self.pos;
                    if self.peek_nth(1) == Some('\n') {
                        self.bump();
                        self.bump();
                        self.emit_newline(Span::new(start, self.pos));
                        self.at_line_start = true;
                    } else {
                        self.bump();
                        return Err(Error::lex(
                            Span::new(start, self.pos),
                            "unexpected carriage return '\\r' without '\\n'",
                        ));
                    }
                }
                _ => {
                    self.at_line_start = false;
                    self.lex_token(ch)?;
                }
            }
        }

        let eof_span = Span::point(self.pos);
        self.push_token(TokenKind::Eof, eof_span);

        Ok(std::mem::take(&mut self.tokens))
    }

    fn lex_token(&mut self, ch: char) -> Result<(), Error> {
        match ch {
            ':' => self.lex_single(TokenKind::Colon),
            '.' => self.lex_single(TokenKind::Dot),
            ',' => self.lex_single(TokenKind::Comma),
            '{' => {
                self.flow_depth += 1;
                self.lex_single(TokenKind::LBrace);
            }
            '}' => {
                self.flow_depth = self.flow_depth.saturating_sub(1);
                self.lex_single(TokenKind::RBrace);
            }
            '[' => {
                self.flow_depth += 1;
                self.lex_single(TokenKind::LBracket);
            }
            ']' => {
                self.flow_depth = self.flow_depth.saturating_sub(1);
                self.lex_single(TokenKind::RBracket);
            }
            '-' => self.lex_dash_or_number()?,
            '"' => self.lex_string()?,
            '\'' => self.lex_indented_string()?,
            '0'..='9' => self.lex_number()?,
            c if is_ident_start(c) => self.lex_ident(),
            other => {
                let start = self.pos;
                self.bump();
                return Err(Error::lex(
                    Span::new(start, self.pos),
                    format!("unexpected character '{other}'"),
                ));
            }
        }

        Ok(())
    }

    fn lex_single(&mut self, kind: TokenKind<'de>) {
        let start = self.pos;
        self.bump();
        self.push_token(kind, Span::new(start, self.pos));
    }

    fn lex_dash_or_number(&mut self) -> Result<(), Error> {
        match self.peek_nth(1) {
            Some('0'..='9') => self.lex_number(),
            None | Some(' ' | '\t' | '\n' | '\r' | '#') => {
                self.lex_single(TokenKind::Dash);
                Ok(())
            }
            Some(other) => {
                let start = self.pos;
                self.bump();
                self.bump();
                Err(Error::lex(
                    Span::new(start, self.pos),
                    format!("unexpected character '{other}' after '-'"),
                ))
            }
        }
    }

    fn lex_ident(&mut self) {
        let start = self.pos;

        while let Some(ch) = self.peek() {
            if is_ident_continue(ch) {
                self.bump();
            } else {
                break;
            }
        }

        let ident = Cow::Borrowed(&self.src[start.offset..self.pos.offset]);
        self.push_token(TokenKind::Ident(ident), Span::new(start, self.pos));
    }

    fn lex_string(&mut self) -> Result<(), Error> {
        let start = self.pos;
        self.bump(); // opening '"'
        let content_start = self.pos.offset;
        let mut owned: Option<String> = None;

        while let Some(ch) = self.peek() {
            match ch {
                '"' => {
                    let content_end = self.pos.offset;
                    self.bump();
                    let value = owned.map_or_else(|| Cow::Borrowed(&self.src[content_start..content_end]), Cow::Owned);
                    self.push_token(TokenKind::String(value), Span::new(start, self.pos));
                    return Ok(());
                }
                '\\' => {
                    let buf = owned.get_or_insert_with(|| self.src[content_start..self.pos.offset].to_owned());
                    let escaped = self.lex_string_escape()?;
                    buf.push(escaped);
                }
                '\n' => {
                    return Err(Error::lex(Span::new(start, self.pos), "unterminated string literal"));
                }
                '\r' if self.peek_nth(1) == Some('\n') => {
                    return Err(Error::lex(Span::new(start, self.pos), "unterminated string literal"));
                }
                c if (c as u32) < 0x20 => {
                    let err_start = self.pos;
                    self.bump();
                    return Err(Error::lex(
                        Span::new(err_start, self.pos),
                        format!("unescaped control character U+{:04X} in string literal", c as u32),
                    ));
                }
                c => {
                    self.bump();
                    if let Some(buf) = &mut owned {
                        buf.push(c);
                    }
                }
            }
        }

        Err(Error::lex(Span::new(start, self.pos), "unterminated string literal"))
    }

    fn lex_string_escape(&mut self) -> Result<char, Error> {
        let esc_start = self.pos;
        self.bump(); // '\'

        let Some(esc) = self.bump() else {
            return Err(Error::lex(
                Span::new(esc_start, self.pos),
                "unterminated escape sequence",
            ));
        };

        match esc {
            '"' => Ok('"'),
            '\\' => Ok('\\'),
            '/' => Ok('/'),
            'b' => Ok('\u{0008}'),
            'f' => Ok('\u{000C}'),
            'n' => Ok('\n'),
            'r' => Ok('\r'),
            't' => Ok('\t'),
            'u' => self.lex_unicode_escape(esc_start),
            other => Err(Error::lex(
                Span::new(esc_start, self.pos),
                format!("unknown escape sequence '\\{other}'"),
            )),
        }
    }

    fn lex_unicode_escape(&mut self, esc_start: Position) -> Result<char, Error> {
        if self.peek() == Some('{') {
            self.bump();
            let digits_start = self.pos.offset;

            while let Some(ch) = self.peek() {
                if ch == '}' {
                    break;
                }
                if !ch.is_ascii_hexdigit() {
                    let bad_start = self.pos;
                    self.bump();
                    return Err(Error::lex(
                        Span::new(bad_start, self.pos),
                        format!("invalid hex digit '{ch}' in unicode escape"),
                    ));
                }
                self.bump();
            }

            let digits = &self.src[digits_start..self.pos.offset];

            if self.bump() != Some('}') {
                return Err(Error::lex(
                    Span::new(esc_start, self.pos),
                    "unterminated '\\u{...}' escape",
                ));
            }
            if digits.is_empty() || digits.len() > 6 {
                return Err(Error::lex(
                    Span::new(esc_start, self.pos),
                    "unicode escape '\\u{...}' must have 1 to 6 hex digits",
                ));
            }

            let code_point = u32::from_str_radix(digits, 16)
                .map_err(|_| Error::lex(Span::new(esc_start, self.pos), "invalid unicode scalar value"))?;

            return char::from_u32(code_point)
                .ok_or_else(|| Error::lex(Span::new(esc_start, self.pos), "invalid unicode scalar value"));
        }

        let high = self.lex_hex4(esc_start)?;

        if (0xD800..=0xDBFF).contains(&high) {
            if self.peek() != Some('\\') || self.peek_nth(1) != Some('u') {
                return Err(Error::lex(
                    Span::new(esc_start, self.pos),
                    "high surrogate '\\uXXXX' must be followed by a low surrogate",
                ));
            }

            let low_start = self.pos;
            self.bump();
            self.bump();
            let low = self.lex_hex4(low_start)?;

            if !(0xDC00..=0xDFFF).contains(&low) {
                return Err(Error::lex(
                    Span::new(low_start, self.pos),
                    "expected low surrogate '\\uDC00'..'\\uDFFF'",
                ));
            }

            let combined = 0x10000 + (((u32::from(high) - 0xD800) << 10) | (u32::from(low) - 0xDC00));

            return char::from_u32(combined)
                .ok_or_else(|| Error::lex(Span::new(esc_start, self.pos), "invalid surrogate pair"));
        }

        if (0xDC00..=0xDFFF).contains(&high) {
            return Err(Error::lex(
                Span::new(esc_start, self.pos),
                "unexpected lone low surrogate",
            ));
        }

        char::from_u32(u32::from(high))
            .ok_or_else(|| Error::lex(Span::new(esc_start, self.pos), "invalid unicode scalar value"))
    }

    fn lex_hex4(&mut self, esc_start: Position) -> Result<u16, Error> {
        let digits_start = self.pos.offset;

        for _ in 0..4 {
            match self.peek() {
                Some(ch) if ch.is_ascii_hexdigit() => {
                    self.bump();
                }
                _ => {
                    return Err(Error::lex(
                        Span::new(esc_start, self.pos),
                        "expected 4 hexadecimal digits in '\\uXXXX' escape",
                    ));
                }
            }
        }

        u16::from_str_radix(&self.src[digits_start..self.pos.offset], 16)
            .map_err(|_| Error::lex(Span::new(esc_start, self.pos), "invalid '\\uXXXX' escape"))
    }

    fn lex_indented_string(&mut self) -> Result<(), Error> {
        let start = self.pos;

        if self.peek_nth(1) != Some('\'') {
            self.bump();
            return Err(Error::lex(
                Span::new(start, self.pos),
                "unexpected single quote; use \"...\" for strings or ''...'' for indented strings",
            ));
        }

        self.bump();
        self.bump();
        let content_start = self.pos.offset;
        let mut has_escapes = false;

        while let Some(ch) = self.peek() {
            if ch == '\'' && self.peek_nth(1) == Some('\'') {
                match self.peek_nth(2) {
                    Some('\'') => {
                        has_escapes = true;
                        self.bump();
                        self.bump();
                        self.bump();
                    }
                    Some('\\') => {
                        has_escapes = true;
                        let esc_start = self.pos;
                        self.bump();
                        self.bump();
                        self.bump();
                        match self.bump() {
                            Some('\'' | '\\' | 'n' | 'r' | 't') => {}
                            Some(other) => {
                                return Err(Error::lex(
                                    Span::new(esc_start, self.pos),
                                    format!("unknown indented-string escape ''\\{other}"),
                                ));
                            }
                            None => {
                                return Err(Error::lex(
                                    Span::new(esc_start, self.pos),
                                    "unterminated escape in indented string",
                                ));
                            }
                        }
                    }
                    _ => {
                        let content_end = self.pos.offset;
                        self.bump();
                        self.bump();
                        let raw = &self.src[content_start..content_end];
                        let decoded = decode_indented_string(raw, has_escapes);
                        self.push_token(TokenKind::IndentedString(decoded), Span::new(start, self.pos));
                        return Ok(());
                    }
                }
            } else {
                self.bump();
            }
        }

        Err(Error::lex(
            Span::new(start, self.pos),
            "unterminated indented string literal ''...''",
        ))
    }

    fn lex_number(&mut self) -> Result<(), Error> {
        let start = self.pos;
        let negative = if self.peek() == Some('-') {
            self.bump();
            true
        } else {
            false
        };

        if self.peek() == Some('0') {
            match self.peek_nth(1) {
                Some('x') => return self.lex_radix_int(start, negative, 16),
                Some('o') => return self.lex_radix_int(start, negative, 8),
                Some('b') => return self.lex_radix_int(start, negative, 2),
                Some('X' | 'O' | 'B') => {
                    self.bump();
                    self.bump();
                    return Err(Error::lex(
                        Span::new(start, self.pos),
                        "radix prefixes must be lowercase ('0x', '0o', or '0b')",
                    ));
                }
                Some('0'..='9' | '_') => {
                    self.bump();
                    self.bump();
                    return Err(Error::lex(
                        Span::new(start, self.pos),
                        "leading zeros are not allowed in decimal numbers",
                    ));
                }
                _ => {}
            }
        }

        let int_digits = self.consume_digits(10, start)?;
        let mut is_float = false;

        if self.peek() == Some('.') {
            is_float = true;
            self.bump();
            if !self.peek().is_some_and(|c| c.is_ascii_digit()) {
                return Err(Error::lex(
                    Span::new(start, self.pos),
                    "expected digits after decimal point in float literal",
                ));
            }
            self.consume_digits(10, start)?;
        }

        if matches!(self.peek(), Some('e' | 'E')) {
            is_float = true;
            self.bump();
            if matches!(self.peek(), Some('+' | '-')) {
                self.bump();
            }
            if !self.peek().is_some_and(|c| c.is_ascii_digit()) {
                return Err(Error::lex(
                    Span::new(start, self.pos),
                    "expected digits in float exponent",
                ));
            }
            self.consume_digits(10, start)?;
        }

        self.reject_trailing_ident_chars(start)?;

        let span = Span::new(start, self.pos);

        if is_float {
            let clean: String = self.src[start.offset..self.pos.offset]
                .chars()
                .filter(|&c| c != '_')
                .collect();
            let parsed = clean
                .parse::<f64>()
                .map_err(|_| Error::lex(span, "invalid floating-point literal"))?;
            let number = Number::from_f64(parsed)
                .ok_or_else(|| Error::lex(span, "floating-point literal overflows finite range"))?;
            self.push_token(TokenKind::Number(number), span);
        } else {
            let number = parse_signed_integer(negative, int_digits.as_str(), 10, span)?;
            self.push_token(TokenKind::Number(number), span);
        }

        Ok(())
    }

    fn lex_radix_int(&mut self, start: Position, negative: bool, radix: u32) -> Result<(), Error> {
        self.bump(); // '0'
        self.bump(); // 'x' / 'o' / 'b'

        if !self.peek().is_some_and(|c| c.is_digit(radix)) {
            return Err(Error::lex(
                Span::new(start, self.pos),
                format!("expected base-{radix} digits after radix prefix"),
            ));
        }

        let digits = self.consume_digits(radix, start)?;
        self.reject_trailing_ident_chars(start)?;

        let span = Span::new(start, self.pos);
        let number = parse_signed_integer(negative, digits.as_str(), radix, span)?;
        self.push_token(TokenKind::Number(number), span);

        Ok(())
    }

    fn consume_digits(&mut self, radix: u32, start: Position) -> Result<String, Error> {
        let mut digits = String::new();
        let mut prev_underscore = false;

        while let Some(ch) = self.peek() {
            if ch == '_' {
                if digits.is_empty() || prev_underscore {
                    self.bump();
                    return Err(Error::lex(
                        Span::new(start, self.pos),
                        "invalid underscore placement in number",
                    ));
                }
                prev_underscore = true;
                self.bump();
            } else if ch.is_digit(radix) {
                prev_underscore = false;
                digits.push(ch);
                self.bump();
            } else {
                break;
            }
        }

        if prev_underscore {
            return Err(Error::lex(
                Span::new(start, self.pos),
                "trailing underscore in number literal",
            ));
        }

        Ok(digits)
    }

    fn reject_trailing_ident_chars(&mut self, start: Position) -> Result<(), Error> {
        if let Some(ch) = self.peek()
            && (ch.is_ascii_alphanumeric() || ch == '_')
        {
            self.bump();
            return Err(Error::lex(
                Span::new(start, self.pos),
                format!("unexpected character '{ch}' in number literal"),
            ));
        }

        Ok(())
    }
}

fn parse_signed_integer(negative: bool, digits: &str, radix: u32, span: Span) -> Result<Number, Error> {
    let magnitude =
        u64::from_str_radix(digits, radix).map_err(|_| Error::lex(span, "integer literal out of 64-bit range"))?;

    if !negative {
        return Ok(Number::from_u64(magnitude));
    }

    if magnitude == 0 {
        return Ok(Number::from_i64(0));
    }

    let min_abs = i64::MIN.unsigned_abs();

    if magnitude == min_abs {
        return Ok(Number::from_i64(i64::MIN));
    }

    if let Ok(positive) = i64::try_from(magnitude) {
        return Ok(Number::from_i64(-positive));
    }

    Err(Error::lex(span, "negative integer literal out of 64-bit signed range"))
}

const fn is_ident_start(ch: char) -> bool {
    ch.is_ascii_alphabetic() || ch == '_'
}

const fn is_ident_continue(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_' || ch == '-'
}

fn decode_indented_string(raw: &str, has_escapes: bool) -> Cow<'_, str> {
    if !has_escapes && !raw.contains('\n') && !raw.contains('\r') {
        let stripped = if raw.bytes().all(|b| b == b' ') {
            ""
        } else {
            raw.trim_start_matches(' ')
        };
        return Cow::Borrowed(stripped);
    }

    let normalized: Cow<'_, str> = if raw.contains("\r\n") {
        Cow::Owned(raw.replace("\r\n", "\n"))
    } else {
        Cow::Borrowed(raw)
    };

    let stripped_first = strip_opening_newline(normalized.as_ref());
    let mut lines: Vec<&str> = stripped_first.split('\n').collect();

    let min_indent = lines
        .iter()
        .filter(|line| line.bytes().any(|b| b != b' '))
        .map(|line| line.bytes().take_while(|&b| b == b' ').count())
        .min()
        .unwrap_or(0);

    for line in &mut lines {
        let leading = line.bytes().take_while(|&b| b == b' ').count();
        let strip = leading.min(min_indent);
        *line = &line[strip..];
    }

    if let Some(last) = lines.last_mut()
        && last.bytes().all(|b| b == b' ')
    {
        *last = "";
    }

    let dedented = lines.join("\n");
    if has_escapes {
        Cow::Owned(expand_indented_escapes(dedented.as_str()))
    } else {
        Cow::Owned(dedented)
    }
}

fn strip_opening_newline(raw: &str) -> &str {
    for (byte_idx, ch) in raw.char_indices() {
        match ch {
            ' ' => {}
            '\n' => return &raw[byte_idx + 1..],
            _ => return raw,
        }
    }

    raw
}

fn expand_indented_escapes(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();

    while let Some(ch) = chars.next() {
        if ch == '\'' && chars.peek() == Some(&'\'') {
            chars.next();
            match chars.peek() {
                Some(&'\'') => {
                    chars.next();
                    out.push_str("''");
                }
                Some(&'\\') => {
                    chars.next();
                    match chars.next() {
                        Some('\'') => out.push('\''),
                        Some('\\') => out.push('\\'),
                        Some('n') => out.push('\n'),
                        Some('r') => out.push('\r'),
                        Some('t') => out.push('\t'),
                        Some(other) => out.push(other),
                        None => {}
                    }
                }
                _ => out.push_str("''"),
            }
        } else {
            out.push(ch);
        }
    }

    out
}
