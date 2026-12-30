// Derived from DBeaver Community DataExporterCSV, Apache-2.0.
// Copyright (C) 2010-2026 DBeaver Corp and others.
use std::borrow::Cow;
use std::io::{self, Write};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuoteStrategy {
    Disabled,
    Strings,
    AllButNumbers,
    All,
    AllIncludingNulls,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaderQuoting {
    Always,
    WhenNecessary,
    Never,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaderPosition {
    Top,
    Bottom,
    Both,
    None,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaderCase {
    Upper,
    Lower,
    AsIs,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArrayFormat {
    Square,
    Curly,
    Round,
}
impl ArrayFormat {
    fn chars(self) -> (char, char) {
        match self {
            Self::Square => ('[', ']'),
            Self::Curly => ('{', '}'),
            Self::Round => ('(', ')'),
        }
    }
}

/// Delimiters and line-feed replacements are decoded as in DBeaver's settings.
#[derive(Debug, Clone)]
pub struct CsvOptions {
    pub delimiter: String,
    pub row_delimiter: String,
    pub quote: String,
    pub quote_never: bool,
    pub strategy: QuoteStrategy,
    pub escape_formulas: bool,
    pub null_marker: String,
    pub line_feed_escape: String,
    pub header_quoting: HeaderQuoting,
    pub header_case: HeaderCase,
    pub header_position: HeaderPosition,
    pub array_format: ArrayFormat,
}
impl Default for CsvOptions {
    fn default() -> Self {
        Self {
            delimiter: ",".into(),
            row_delimiter: "\n".into(),
            quote: "\"".into(),
            quote_never: false,
            strategy: QuoteStrategy::Disabled,
            escape_formulas: true,
            null_marker: String::new(),
            line_feed_escape: String::new(),
            header_quoting: HeaderQuoting::Always,
            header_case: HeaderCase::Upper,
            header_position: HeaderPosition::Top,
            array_format: ArrayFormat::Curly,
        }
    }
}

/// A number is the exact display string from the numeric value handler.
/// Binary values use the desktop adapter's pre-encoded hexadecimal representation.
#[derive(Debug, Clone, Copy)]
pub enum Field<'a> {
    Null,
    Text(&'a str),
    Number(&'a str),
    Date(&'a str),
    Array(&'a str),
    TextContent(&'a str),
    Binary(&'a str),
}

pub struct CsvWriter<W> {
    out: W,
    options: CsvOptions,
    footer: Option<Vec<String>>,
}
impl<W: Write> CsvWriter<W> {
    pub fn new(out: W, mut options: CsvOptions) -> io::Result<Self> {
        options.delimiter = expand(&options.delimiter);
        if options.delimiter.is_empty() {
            options.delimiter = ",".into();
        }
        options.row_delimiter = expand(&options.row_delimiter);
        if options.row_delimiter.is_empty() {
            options.row_delimiter = ",".into();
        } else if options
            .row_delimiter
            .trim_matches(|ch: char| ch <= ' ')
            .eq_ignore_ascii_case("default")
        {
            options.row_delimiter = if cfg!(windows) { "\r\n" } else { "\n" }.into();
        }
        options.line_feed_escape = expand(&options.line_feed_escape);
        if options.quote_never {
            options.quote.clear();
        } else if options.quote.is_empty() {
            options.quote = "\"".into();
        }
        if !options.quote.is_empty() && options.delimiter.starts_with(&options.quote) {
            return Err(invalid(format!(
                "Separator cant start with Quote. Separator: [{}] Quote [{}]",
                options.delimiter, options.quote
            )));
        }
        Ok(Self {
            out,
            options,
            footer: None,
        })
    }

    /// Labels have already been resolved from the source's metadata by the caller.
    pub fn header(&mut self, labels: &[String]) -> io::Result<()> {
        if matches!(
            self.options.header_position,
            HeaderPosition::Top | HeaderPosition::Both
        ) {
            self.write_header(labels)?;
        }
        if matches!(
            self.options.header_position,
            HeaderPosition::Bottom | HeaderPosition::Both
        ) {
            self.footer = Some(labels.to_vec());
        }
        Ok(())
    }
    fn write_header(&mut self, labels: &[String]) -> io::Result<()> {
        for (index, label) in labels.iter().enumerate() {
            if index != 0 {
                self.out.write_all(self.options.delimiter.as_bytes())?;
            }
            let header = match self.options.header_case {
                HeaderCase::AsIs => Cow::Borrowed(label.as_str()),
                HeaderCase::Upper => Cow::Owned(label.to_uppercase()),
                HeaderCase::Lower => Cow::Owned(label.to_lowercase()),
            };
            let value = sanitize(&header, self.options.escape_formulas);
            self.cell(
                &value,
                self.options.header_quoting == HeaderQuoting::Always,
                true,
            )?;
        }
        self.out.write_all(self.options.row_delimiter.as_bytes())
    }
    pub fn row(&mut self, fields: &[Field<'_>]) -> io::Result<()> {
        for (index, &field) in fields.iter().enumerate() {
            if index != 0 {
                self.out.write_all(self.options.delimiter.as_bytes())?;
            }
            match field {
                Field::Null => {
                    if !self.options.null_marker.is_empty() {
                        let marker = self.options.null_marker.clone();
                        self.cell(
                            &marker,
                            self.options.strategy == QuoteStrategy::AllButNumbers,
                            false,
                        )?;
                    } else if self.options.strategy == QuoteStrategy::AllIncludingNulls {
                        self.cell("", true, false)?;
                    }
                }
                Field::Binary(hex) => {
                    if !hex.len().is_multiple_of(2) || !hex.bytes().all(|v| v.is_ascii_hexdigit()) {
                        return Err(invalid("Binary data must use hexadecimal byte pairs"));
                    }
                    self.out.write_all(hex.as_bytes())?;
                }
                Field::Number(value) => self.cell(value, false, false)?,
                Field::Date(value) | Field::TextContent(value) => {
                    let quote = matches!(field, Field::Date(_))
                        && self.options.strategy == QuoteStrategy::AllButNumbers;
                    self.cell(&sanitize(value, self.options.escape_formulas), quote, false)?;
                }
                Field::Text(value) | Field::Array(value) => {
                    let value = if matches!(field, Field::Array(_)) {
                        format_array(value, self.options.array_format)?
                    } else {
                        Cow::Borrowed(value)
                    };
                    let quote = match self.options.strategy {
                        QuoteStrategy::Disabled => value.chars().next().is_some_and(java_digit),
                        QuoteStrategy::Strings => !value.is_empty(),
                        QuoteStrategy::AllButNumbers => true,
                        _ => false,
                    };
                    self.cell(
                        &sanitize(&value, self.options.escape_formulas),
                        quote,
                        false,
                    )?;
                }
            }
        }
        self.out.write_all(self.options.row_delimiter.as_bytes())
    }
    pub fn finish(mut self) -> io::Result<W> {
        if let Some(labels) = self.footer.take() {
            self.write_header(&labels)?;
        }
        self.out.flush()?;
        Ok(self.out)
    }
    fn cell(&mut self, value: &str, force: bool, header: bool) -> io::Result<()> {
        let opts = &self.options;
        let replace = !opts.line_feed_escape.is_empty() && value.contains('\n');
        let value = if replace {
            Cow::Owned(replace_line_breaks(value, &opts.line_feed_escape)?)
        } else {
            Cow::Borrowed(value)
        };
        let allow = !opts.quote_never && (!header || opts.header_quoting != HeaderQuoting::Never);
        // The source only doubles quotes of length one measured in Java UTF-16 code units.
        let double = allow && opts.quote.encode_utf16().count() == 1 && value.contains(&opts.quote);
        let use_strategy = !header
            && (value.is_empty()
                || matches!(
                    opts.strategy,
                    QuoteStrategy::All | QuoteStrategy::AllIncludingNulls
                ));
        let quote = allow
            && (force
                || replace
                || double
                || use_strategy
                || value.contains(&opts.delimiter)
                || value.contains(['\r', '\n']));
        if quote {
            self.out.write_all(opts.quote.as_bytes())?;
        }
        if double {
            for part in value.split_inclusive(opts.quote.as_str()) {
                self.out.write_all(part.as_bytes())?;
                if part.ends_with(opts.quote.as_str()) {
                    self.out.write_all(opts.quote.as_bytes())?;
                }
            }
        } else {
            self.out.write_all(value.as_bytes())?;
        }
        if quote {
            self.out.write_all(opts.quote.as_bytes())?;
        }
        Ok(())
    }
}
fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.into())
}
fn expand(s: &str) -> String {
    s.replace("\\t", "\t")
        .replace("\\n", "\n")
        .replace("\\r", "\r")
}
fn sanitize(value: &str, enabled: bool) -> Cow<'_, str> {
    if enabled && value.starts_with(['=', '+', '-', '@', '\t', '\r', '\n', '＝', '＋', '－', '＠'])
    {
        Cow::Owned(format!("'{value}"))
    } else {
        Cow::Borrowed(value)
    }
}
fn java_digit(c: char) -> bool {
    // Java Character.isDigit(charAt(0)) examines only the first UTF-16 unit.
    // BMP decimal blocks (Nd), excluding fractions, superscripts and Roman numerals.
    const ZEROES: &[u32] = &[
        0x30, 0x660, 0x6f0, 0x7c0, 0x966, 0x9e6, 0xa66, 0xae6, 0xb66, 0xbe6, 0xc66, 0xce6, 0xd66,
        0xde6, 0xe50, 0xed0, 0xf20, 0x1040, 0x1090, 0x17e0, 0x1810, 0x1946, 0x19d0, 0x1a80, 0x1a90,
        0x1b50, 0x1bb0, 0x1c40, 0x1c50, 0xa620, 0xa8d0, 0xa900, 0xa9d0, 0xa9f0, 0xaa50, 0xabf0,
        0xff10,
    ];
    ZEROES
        .iter()
        .any(|zero| (c as u32).wrapping_sub(*zero) < 10)
}
fn format_array(value: &str, format: ArrayFormat) -> io::Result<Cow<'_, str>> {
    if value.is_empty() {
        return Ok(Cow::Borrowed(value));
    }
    let value = value.trim_matches(|c: char| c <= ' ');
    let source = match value.chars().next() {
        Some('[') => ArrayFormat::Square,
        Some('(') => ArrayFormat::Round,
        Some(_) => ArrayFormat::Curly,
        None => return Err(invalid("Empty array representation after trimming")),
    };
    if source == format {
        return Ok(Cow::Borrowed(value));
    }
    let (open, close) = source.chars();
    let (new_open, new_close) = format.chars();
    let mut quoted = false;
    Ok(Cow::Owned(
        value
            .chars()
            .map(|c| {
                if c == '"' {
                    quoted = !quoted;
                }
                if !quoted && c == open {
                    new_open
                } else if !quoted && c == close {
                    new_close
                } else {
                    c
                }
            })
            .collect(),
    ))
}
// The upstream regular expression matches CRLF or LF. A lone CR survives unchanged.
fn replace_line_breaks(value: &str, replacement: &str) -> io::Result<String> {
    let mut result = String::with_capacity(value.len());
    for part in value.split_inclusive('\n') {
        let Some(prefix) = part.strip_suffix('\n') else {
            result.push_str(part);
            continue;
        };
        let (prefix, matched) = prefix
            .strip_suffix('\r')
            .map_or((prefix, "\n"), |p| (p, "\r\n"));
        result.push_str(prefix);
        // Java Matcher.replaceAll accepts escaped literals and a reference to the whole match.
        let mut iter = replacement.chars().peekable();
        while let Some(c) = iter.next() {
            match c {
                '\\' => result.push(
                    iter.next()
                        .ok_or_else(|| invalid("character to be escaped is missing"))?,
                ),
                '$' if iter.next_if_eq(&'0').is_some() => {
                    while iter.next_if_eq(&'0').is_some() {}
                    result.push_str(matched);
                }
                '$' => return Err(invalid("Illegal group reference")),
                _ => result.push(c),
            }
        }
    }
    Ok(result)
}
