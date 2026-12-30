//! CI-only adapter for rust/oracle/compare.py. Inputs are synthetic fixture values.
use csv_export::{
    ArrayFormat, CsvOptions, CsvWriter, Field, HeaderCase, HeaderPosition, HeaderQuoting,
    QuoteStrategy,
};
use std::io::{self, Write};
fn main() -> io::Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let options = CsvOptions {
        delimiter: args[0].clone(),
        row_delimiter: args[1].clone(),
        quote: args[2].clone(),
        quote_never: args[3] == "true",
        strategy: match args[4].as_str() {
            "all" | "true" => QuoteStrategy::All,
            "strings" => QuoteStrategy::Strings,
            "all but numbers" => QuoteStrategy::AllButNumbers,
            "all including nulls" => QuoteStrategy::AllIncludingNulls,
            _ => QuoteStrategy::Disabled,
        },
        escape_formulas: args[5] == "true",
        null_marker: args[6].clone(),
        line_feed_escape: args[7].clone(),
        header_quoting: match args[8].as_str() {
            "never" => HeaderQuoting::Never,
            "when necessary" => HeaderQuoting::WhenNecessary,
            _ => HeaderQuoting::Always,
        },
        header_case: match args[9].as_str() {
            "lower" => HeaderCase::Lower,
            "as is" => HeaderCase::AsIs,
            _ => HeaderCase::Upper,
        },
        header_position: match args[10].as_str() {
            "none" => HeaderPosition::None,
            "bottom" => HeaderPosition::Bottom,
            "both" => HeaderPosition::Both,
            _ => HeaderPosition::Top,
        },
        array_format: match args[11].as_str() {
            "[ ]" => ArrayFormat::Square,
            "( )" => ArrayFormat::Round,
            _ => ArrayFormat::Curly,
        },
    };
    let mut out = io::stdout().lock();
    let mut csv = match CsvWriter::new(&mut out, options) {
        Ok(w) => w,
        Err(e) => return write!(out, "DBException: {e}"),
    };
    let (names, values) = args[12..].split_at((args.len() - 12) / 2);
    let fields = values
        .iter()
        .map(|field| {
            let (kind, value) = field.split_at(1);
            match kind {
                "n" => Field::Number(value),
                "a" => Field::Array(value),
                "z" => Field::Null,
                "c" => Field::TextContent(value),
                _ => Field::Text(value),
            }
        })
        .collect::<Vec<_>>();
    csv.header(names)?;
    csv.row(&fields)?;
    csv.finish()?;
    Ok(())
}
