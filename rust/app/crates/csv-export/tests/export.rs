// Regression cases derived from DataExporterCSVTest (Apache-2.0).
use csv_export::{
    ArrayFormat, CsvOptions, CsvWriter, Field, HeaderPosition, HeaderQuoting, QuoteStrategy,
};
use std::io::{self, Write};

fn render(options: CsvOptions, names: &[&str], fields: &[Field<'_>]) -> io::Result<String> {
    let mut w = CsvWriter::new(Vec::new(), options)?;
    if !names.is_empty() {
        w.header(&names.iter().map(|s| s.to_string()).collect::<Vec<_>>())?;
    }
    if !fields.is_empty() {
        w.row(fields)?;
    }
    String::from_utf8(w.finish()?).map_err(io::Error::other)
}

#[test]
fn header_and_data_quoting_are_independent() -> io::Result<()> {
    let options = CsvOptions {
        header_quoting: HeaderQuoting::WhenNecessary,
        strategy: QuoteStrategy::All,
        ..Default::default()
    };
    let names = ["plain", "a,b", "a\"b", "a\nb"];
    let row = [
        Field::Text("hi"),
        Field::Text(" a "),
        Field::Text("b"),
        Field::Null,
    ];
    assert_eq!(
        render(options.clone(), &names, &row)?,
        "PLAIN,\"A,B\",\"A\"\"B\",\"A\nB\"\n\"hi\",\" a \",\"b\",\n"
    );
    let never = CsvOptions {
        header_quoting: HeaderQuoting::Never,
        ..options
    };
    assert_eq!(render(never, &["a,b", "a\"b"], &[])?, "A,B,A\"B\n");
    let disabled = CsvOptions {
        quote_never: true,
        ..Default::default()
    };
    assert_eq!(
        render(disabled, &["a,b"], &[Field::Text("hi, there")])?,
        "A,B\nhi, there\n"
    );
    Ok(())
}
#[test]
fn preserves_types_nulls_unicode_and_spaces() -> io::Result<()> {
    let row = [
        Field::Null,
        Field::Text(""),
        Field::Number("-42"),
        Field::Text("-42"),
        Field::Text("  a "),
        Field::Text("۱۲۳"),
        Field::Text("سلام🌍"),
        Field::Text("²x"),
        Field::TextContent("123"),
        Field::Binary("00FF"),
    ];
    assert_eq!(
        render(CsvOptions::default(), &[], &row)?,
        ",\"\",-42,'-42,  a ,\"۱۲۳\",سلام🌍,²x,123,00FF\n"
    );
    let options = CsvOptions {
        strategy: QuoteStrategy::AllIncludingNulls,
        ..Default::default()
    };
    assert_eq!(
        render(
            options,
            &[],
            &[Field::Null, Field::Number("9223372036854775807")]
        )?,
        "\"\",\"9223372036854775807\"\n"
    );
    Ok(())
}
#[test]
fn quotes_and_formula_initiators() -> io::Result<()> {
    for prefix in ["=", "+", "-", "@", "＝", "＋", "－", "＠", "\t"] {
        let value = format!("{prefix}test");
        assert_eq!(
            render(CsvOptions::default(), &[], &[Field::Text(&value)])?,
            format!("'{value}\n")
        );
    }
    let options = CsvOptions {
        delimiter: ",;".into(),
        quote: "~".into(),
        line_feed_escape: "\\t".into(),
        ..Default::default()
    };
    let row = [
        Field::Text("a~b"),
        Field::Text("a,;b"),
        Field::Text("a\r\nb\nc"),
        Field::Text("d\re"),
    ];
    assert_eq!(
        render(options, &[], &row)?,
        "~a~~b~,;~a,;b~,;~a\tb\tc~,;~d\re~\n"
    );
    Ok(())
}
#[test]
fn arrays_and_footer() -> io::Result<()> {
    let options = CsvOptions {
        header_position: HeaderPosition::Both,
        array_format: ArrayFormat::Square,
        ..Default::default()
    };
    assert_eq!(
        render(options, &["ids"], &[Field::Array(" {1,{2},\"{3}\"} ")])?,
        "\"IDS\"\n\"[1,[2],\"\"{3}\"\"]\"\n\"IDS\"\n"
    );
    Ok(())
}
#[test]
fn rejects_ambiguous_separator_and_propagates_io_errors() -> io::Result<()> {
    let options = CsvOptions {
        delimiter: "~~".into(),
        quote: "~".into(),
        ..Default::default()
    };
    assert_eq!(
        render(options, &[], &[]).unwrap_err().to_string(),
        "Separator cant start with Quote. Separator: [~~] Quote [~]"
    );
    struct Broken;
    impl Write for Broken {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::other("write failed"))
        }
        fn flush(&mut self) -> io::Result<()> {
            Err(io::Error::other("flush failed"))
        }
    }
    let mut writer = CsvWriter::new(Broken, CsvOptions::default())?;
    assert!(writer.row(&[Field::Text("one")]).is_err());
    assert!(writer.finish().is_err());
    Ok(())
}
