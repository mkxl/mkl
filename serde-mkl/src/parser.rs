use crate::{
    error::{Error, Span},
    lexer::{Token, TokenKind, tokenize},
    value::{Map, Number, Value},
};
use indexmap::IndexMap;
use std::borrow::Cow;

pub type ParsedMap<'de> = IndexMap<Cow<'de, str>, ParsedValue<'de>>;

/// Internal zero-copy parsed representation borrowing unescaped keys and strings from the input.
#[derive(Clone, Debug, PartialEq)]
pub enum ParsedValue<'de> {
    Null,
    Bool(bool),
    Number(Number),
    String(Cow<'de, str>),
    List(Vec<Self>),
    Map(ParsedMap<'de>),
}

impl<'de> ParsedValue<'de> {
    fn empty_map() -> Self {
        Self::Map(ParsedMap::new())
    }

    const fn as_map_mut(&mut self) -> Option<&mut ParsedMap<'de>> {
        match self {
            Self::Map(map) => Some(map),
            _ => None,
        }
    }

    pub fn into_owned(self) -> Value {
        match self {
            Self::Null => Value::Null,
            Self::Bool(value) => Value::Bool(value),
            Self::Number(number) => Value::Number(number),
            Self::String(string) => Value::String(string.into_owned()),
            Self::List(list) => Value::List(list.into_iter().map(Self::into_owned).collect()),
            Self::Map(map) => {
                let mut owned = Map::with_capacity(map.len());
                for (key, value) in map {
                    owned.insert(key.into_owned(), value.into_owned());
                }
                Value::Map(owned)
            }
        }
    }
}

pub fn parse_borrowed(input: &str) -> Result<ParsedValue<'_>, Error> {
    let tokens = tokenize(input)?;
    let mut parser = Parser::new(tokens);

    parser.parse_document()
}

pub fn parse_str(input: &str) -> Result<Value, Error> {
    Ok(parse_borrowed(input)?.into_owned())
}

struct Parser<'de> {
    tokens: Vec<Token<'de>>,
    idx: usize,
}

impl<'de> Parser<'de> {
    const fn new(tokens: Vec<Token<'de>>) -> Self {
        Self { tokens, idx: 0 }
    }

    fn peek(&self) -> &Token<'de> {
        &self.tokens[self.idx]
    }

    fn peek_at(&self, offset: usize) -> Option<&Token<'de>> {
        self.tokens.get(self.idx + offset)
    }

    fn bump(&mut self) -> &Token<'de> {
        let token = &self.tokens[self.idx];

        if self.idx + 1 < self.tokens.len() {
            self.idx += 1;
        }

        token
    }

    fn skip_newlines(&mut self) {
        while matches!(self.peek().kind, TokenKind::Newline) {
            self.bump();
        }
    }

    fn expect_line_end(&mut self) -> Result<(), Error> {
        match self.peek().kind {
            TokenKind::Newline => {
                self.bump();
                Ok(())
            }
            TokenKind::Eof => Ok(()),
            _ => Err(Error::parse(self.peek().span, "expected end of line")),
        }
    }

    fn parse_document(&mut self) -> Result<ParsedValue<'de>, Error> {
        self.skip_newlines();

        if matches!(self.peek().kind, TokenKind::Eof) {
            return Ok(ParsedValue::empty_map());
        }

        let first = self.peek();
        if first.span.start.col != 1 {
            return Err(Error::parse(first.span, "top-level value must start at column 1"));
        }

        let value = if matches!(first.kind, TokenKind::Dash) {
            ParsedValue::List(self.parse_block_list(1)?)
        } else if self.starts_key_path_entry() {
            ParsedValue::Map(self.parse_block_map(1)?)
        } else {
            let value = self.parse_flow_value()?;
            self.expect_line_end()?;
            value
        };

        self.skip_newlines();

        if !matches!(self.peek().kind, TokenKind::Eof) {
            return Err(Error::parse(self.peek().span, "unexpected token at top level"));
        }

        Ok(value)
    }

    fn parse_block_map(&mut self, expected_col: usize) -> Result<ParsedMap<'de>, Error> {
        let mut map = ParsedMap::new();

        loop {
            self.skip_newlines();

            let tok = self.peek();
            if matches!(tok.kind, TokenKind::Eof) {
                break;
            }

            let col = tok.span.start.col;
            if col < expected_col {
                break;
            }
            if col > expected_col {
                return Err(Error::parse(
                    tok.span,
                    format!("unexpected indentation: expected column {expected_col}, found column {col}"),
                ));
            }

            let (path, path_span) = self.parse_key_path()?;
            self.expect_colon()?;
            let value = self.parse_block_value(expected_col)?;

            insert_path(&mut map, path, value, path_span)?;
        }

        Ok(map)
    }

    fn parse_block_value(&mut self, parent_col: usize) -> Result<ParsedValue<'de>, Error> {
        match self.peek().kind {
            TokenKind::Eof => Err(Error::parse(
                self.peek().span,
                "expected value after ':' (use '{}' for an empty map or 'null')",
            )),
            TokenKind::Newline => {
                let nl_span = self.peek().span;
                self.skip_newlines();

                let next = self.peek();
                if matches!(next.kind, TokenKind::Eof) || next.span.start.col <= parent_col {
                    return Err(Error::parse(
                        nl_span,
                        "expected indented block or value after ':' (use '{}' for an empty map or 'null')",
                    ));
                }

                let child_col = next.span.start.col;
                if matches!(next.kind, TokenKind::Dash) {
                    Ok(ParsedValue::List(self.parse_block_list(child_col)?))
                } else {
                    Ok(ParsedValue::Map(self.parse_block_map(child_col)?))
                }
            }
            _ => {
                let value = self.parse_flow_value()?;
                self.expect_line_end()?;
                Ok(value)
            }
        }
    }

    fn parse_block_list(&mut self, expected_col: usize) -> Result<Vec<ParsedValue<'de>>, Error> {
        let mut items = Vec::new();

        loop {
            self.skip_newlines();

            let tok = self.peek();
            if matches!(tok.kind, TokenKind::Eof) {
                break;
            }

            let col = tok.span.start.col;
            if col < expected_col {
                break;
            }
            if col > expected_col {
                return Err(Error::parse(
                    tok.span,
                    format!("unexpected indentation in list: expected column {expected_col}, found column {col}"),
                ));
            }

            if !matches!(tok.kind, TokenKind::Dash) {
                return Err(Error::parse(tok.span, "expected '-' for list item"));
            }

            let dash_span = self.bump().span;
            let item = self.parse_list_item(expected_col, dash_span)?;
            items.push(item);
        }

        Ok(items)
    }

    fn parse_list_item(&mut self, dash_col: usize, dash_span: Span) -> Result<ParsedValue<'de>, Error> {
        match self.peek().kind {
            TokenKind::Eof => Err(Error::parse(dash_span, "expected value after '-'")),
            TokenKind::Newline => {
                self.skip_newlines();

                let next = self.peek();
                if matches!(next.kind, TokenKind::Eof) || next.span.start.col <= dash_col {
                    return Err(Error::parse(dash_span, "expected indented list item value after '-'"));
                }

                let child_col = next.span.start.col;
                if matches!(next.kind, TokenKind::Dash) {
                    Ok(ParsedValue::List(self.parse_block_list(child_col)?))
                } else if self.starts_key_path_entry() {
                    Ok(ParsedValue::Map(self.parse_block_map(child_col)?))
                } else {
                    let value = self.parse_flow_value()?;
                    self.expect_line_end()?;
                    Ok(value)
                }
            }
            TokenKind::Dash => {
                let child_col = self.peek().span.start.col;
                Ok(ParsedValue::List(self.parse_block_list(child_col)?))
            }
            _ => {
                if self.starts_key_path_entry() {
                    let item_col = self.peek().span.start.col;
                    Ok(ParsedValue::Map(self.parse_block_map(item_col)?))
                } else {
                    let value = self.parse_flow_value()?;
                    self.expect_line_end()?;
                    Ok(value)
                }
            }
        }
    }

    fn starts_key_path_entry(&self) -> bool {
        let mut offset = 0;

        if !matches!(
            self.peek_at(offset).map(|tok| &tok.kind),
            Some(TokenKind::Ident(_) | TokenKind::String(_))
        ) {
            return false;
        }
        offset += 1;

        while matches!(self.peek_at(offset).map(|tok| &tok.kind), Some(TokenKind::Dot)) {
            offset += 1;
            if !matches!(
                self.peek_at(offset).map(|tok| &tok.kind),
                Some(TokenKind::Ident(_) | TokenKind::String(_))
            ) {
                return false;
            }
            offset += 1;
        }

        matches!(self.peek_at(offset).map(|tok| &tok.kind), Some(TokenKind::Colon))
    }

    fn parse_key_path(&mut self) -> Result<(Vec<Cow<'de, str>>, Span), Error> {
        let (first_key, mut last_span) = self.parse_key_segment()?;
        let start_span = last_span;
        let mut segments = vec![first_key];

        while matches!(self.peek().kind, TokenKind::Dot) {
            let dot_span = self.bump().span;

            if last_span.end.offset != dot_span.start.offset {
                return Err(Error::parse(
                    dot_span,
                    "whitespace is not allowed before '.' in key path",
                ));
            }

            let (next_key, next_span) = self.parse_key_segment()?;

            if dot_span.end.offset != next_span.start.offset {
                return Err(Error::parse(
                    dot_span,
                    "whitespace is not allowed after '.' in key path",
                ));
            }

            segments.push(next_key);
            last_span = next_span;
        }

        Ok((segments, start_span.merge(last_span)))
    }

    fn parse_key_segment(&mut self) -> Result<(Cow<'de, str>, Span), Error> {
        let tok = self.peek();
        let span = tok.span;

        match &tok.kind {
            TokenKind::Ident(ident) => {
                let key = ident.clone();
                self.bump();
                Ok((key, span))
            }
            TokenKind::String(string) => {
                let key = string.clone();
                self.bump();
                Ok((key, span))
            }
            _ => Err(Error::parse(span, "expected key identifier or quoted string")),
        }
    }

    fn expect_colon(&mut self) -> Result<(), Error> {
        if matches!(self.peek().kind, TokenKind::Colon) {
            self.bump();
            Ok(())
        } else {
            Err(Error::parse(self.peek().span, "expected ':' after key"))
        }
    }

    fn parse_flow_value(&mut self) -> Result<ParsedValue<'de>, Error> {
        let tok = self.peek();
        let span = tok.span;

        match &tok.kind {
            TokenKind::String(string) | TokenKind::IndentedString(string) => {
                let value = ParsedValue::String(string.clone());
                self.bump();
                Ok(value)
            }
            TokenKind::Number(number) => {
                let value = ParsedValue::Number(*number);
                self.bump();
                Ok(value)
            }
            TokenKind::Ident(ident) => {
                let value = match ident.as_ref() {
                    "true" => ParsedValue::Bool(true),
                    "false" => ParsedValue::Bool(false),
                    "null" => ParsedValue::Null,
                    other => {
                        return Err(Error::parse(
                            span,
                            format!("unexpected bare identifier '{other}'; strings must be quoted"),
                        ));
                    }
                };
                self.bump();
                Ok(value)
            }
            TokenKind::LBrace => Ok(ParsedValue::Map(self.parse_flow_map()?)),
            TokenKind::LBracket => Ok(ParsedValue::List(self.parse_flow_list()?)),
            TokenKind::Dash => Err(Error::parse(span, "block list '-' is not allowed in flow context")),
            _ => Err(Error::parse(span, "expected value")),
        }
    }

    fn parse_flow_map(&mut self) -> Result<ParsedMap<'de>, Error> {
        let open_span = self.bump().span; // '{'
        let mut map = ParsedMap::new();

        self.skip_newlines();

        loop {
            match self.peek().kind {
                TokenKind::RBrace => {
                    self.bump();
                    break;
                }
                TokenKind::Eof => {
                    return Err(Error::parse(open_span, "unterminated '{' map"));
                }
                _ => {}
            }

            let (path, path_span) = self.parse_key_path()?;
            self.expect_colon()?;
            self.skip_newlines();
            let value = self.parse_flow_value()?;

            insert_path(&mut map, path, value, path_span)?;

            match self.peek().kind {
                TokenKind::RBrace => {
                    self.bump();
                    break;
                }
                TokenKind::Comma => {
                    self.bump();
                    self.skip_newlines();
                }
                TokenKind::Newline => {
                    self.skip_newlines();
                }
                TokenKind::Eof => {
                    return Err(Error::parse(open_span, "unterminated '{' map"));
                }
                _ => {
                    return Err(Error::parse(
                        self.peek().span,
                        "expected ',' or newline between map entries",
                    ));
                }
            }
        }

        Ok(map)
    }

    fn parse_flow_list(&mut self) -> Result<Vec<ParsedValue<'de>>, Error> {
        let open_span = self.bump().span; // '['
        let mut items = Vec::new();

        self.skip_newlines();

        loop {
            match self.peek().kind {
                TokenKind::RBracket => {
                    self.bump();
                    break;
                }
                TokenKind::Eof => {
                    return Err(Error::parse(open_span, "unterminated '[' list"));
                }
                _ => {}
            }

            let value = self.parse_flow_value()?;
            items.push(value);

            match self.peek().kind {
                TokenKind::RBracket => {
                    self.bump();
                    break;
                }
                TokenKind::Comma => {
                    self.bump();
                    self.skip_newlines();
                }
                TokenKind::Newline => {
                    self.skip_newlines();
                }
                TokenKind::Eof => {
                    return Err(Error::parse(open_span, "unterminated '[' list"));
                }
                _ => {
                    return Err(Error::parse(
                        self.peek().span,
                        "expected ',' or newline between list elements",
                    ));
                }
            }
        }

        Ok(items)
    }
}

fn insert_path<'de>(
    root: &mut ParsedMap<'de>,
    mut segments: Vec<Cow<'de, str>>,
    value: ParsedValue<'de>,
    span: Span,
) -> Result<(), Error> {
    let Some(leaf) = segments.pop() else {
        return Ok(());
    };

    let mut current = root;
    let mut prefix = String::new();

    for segment in segments {
        append_path_segment(&mut prefix, segment.as_ref());

        let entry = current.entry(segment).or_insert_with(ParsedValue::empty_map);
        let Some(child_map) = entry.as_map_mut() else {
            return Err(Error::merge(
                span,
                format!("type conflict at \"{prefix}\": cannot assign nested key under non-map"),
            ));
        };
        current = child_map;
    }

    append_path_segment(&mut prefix, leaf.as_ref());
    merge_entry(current, leaf, value, span, prefix.as_str())
}

fn merge_entry<'de>(
    map: &mut ParsedMap<'de>,
    key: Cow<'de, str>,
    incoming: ParsedValue<'de>,
    span: Span,
    path: &str,
) -> Result<(), Error> {
    let Some(existing) = map.get_mut(&key) else {
        map.insert(key, incoming);
        return Ok(());
    };

    match (existing, incoming) {
        (ParsedValue::Map(existing_map), ParsedValue::Map(incoming_map)) => {
            for (child_key, child_value) in incoming_map {
                let mut child_path = path.to_owned();
                append_path_segment(&mut child_path, child_key.as_ref());
                merge_entry(existing_map, child_key, child_value, span, child_path.as_str())?;
            }
            Ok(())
        }
        (ParsedValue::Map(_), _) | (_, ParsedValue::Map(_)) => Err(Error::merge(
            span,
            format!("type conflict at \"{path}\": cannot merge map with non-map"),
        )),
        _ => Err(Error::merge(span, format!("duplicate key \"{path}\""))),
    }
}

fn append_path_segment(path: &mut String, segment: &str) {
    if !path.is_empty() {
        path.push('.');
    }
    path.push_str(segment);
}
