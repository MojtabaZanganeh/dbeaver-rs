// Copyright 2026 DBeaver RS contributors. Licensed under Apache-2.0.
//! Presentation-only SQLite markup. The native editor owns the original text and selection.
use leptos::prelude::*;

// Keep mixed-direction shaping, input methods and large drafts in the native control.
pub fn enabled(sql: &str) -> bool {
    !sql.is_empty() && sql.len() <= 16_384 && sql.is_ascii()
}

pub fn render(sql: &str) -> impl IntoView + use<> {
    let tokens = if enabled(sql) { lex(sql) } else { vec![] };
    tokens
        .into_iter()
        .map(|(class, text)| view! {<span class=class>{text.to_owned()}</span>})
        .collect_view()
}

fn lex(sql: &str) -> Vec<(&'static str, &str)> {
    let bytes = sql.as_bytes();
    let mut pieces: Vec<(&'static str, &str)> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let start = i;
        let byte = bytes[i];
        i += 1;
        let class = match byte {
            b'-' if bytes.get(i) == Some(&b'-') => {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
                "comment"
            }
            b'/' if bytes.get(i) == Some(&b'*') => {
                i += 1;
                while i < bytes.len() && !(bytes[i] == b'*' && bytes.get(i + 1) == Some(&b'/')) {
                    i += 1;
                }
                i = (i + 2).min(bytes.len());
                "comment"
            }
            b'\'' | b'"' | b'[' | 96 => {
                let end = if byte == b'[' { b']' } else { byte };
                while i < bytes.len() {
                    let current = bytes[i];
                    i += 1;
                    if current == end {
                        if byte != b'[' && bytes.get(i) == Some(&end) {
                            i += 1;
                        } else {
                            break;
                        }
                    }
                }
                if byte == b'\'' {
                    "string"
                } else {
                    "identifier"
                }
            }
            b'0'..=b'9' => {
                while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                    i += 1;
                }
                "numeric"
            }
            c if c.is_ascii_alphabetic() || c == b'_' => {
                while i < bytes.len()
                    && (bytes[i].is_ascii_alphanumeric() || matches!(bytes[i], b'_' | b'$'))
                {
                    i += 1;
                }
                match sql[start..i].to_ascii_uppercase().as_str() {
                    "SELECT" | "FROM" | "AS" | "WHERE" | "ORDER" | "BY" | "LIMIT" | "OFFSET"
                    | "ASC" | "DESC" | "GROUP" | "HAVING" | "DISTINCT" | "WITH" | "RECURSIVE"
                    | "UNION" | "ALL" | "AND" | "OR" | "ON" | "NULL" | "NOT" | "IS" | "IN"
                    | "LIKE" | "BETWEEN" | "JOIN" | "LEFT" | "RIGHT" | "INNER" | "OUTER"
                    | "CROSS" | "CASE" | "WHEN" | "THEN" | "ELSE" | "END" | "INSERT" | "INTO"
                    | "VALUES" | "UPDATE" | "DELETE" | "SET" | "CREATE" | "TABLE" | "ALTER"
                    | "DROP" | "VIEW" | "INDEX" | "BEGIN" | "COMMIT" | "ROLLBACK" | "RETURNING"
                    | "PRAGMA" | "EXPLAIN" => "keyword",
                    "SUM" | "AVG" | "MAX" | "MIN" | "COALESCE" | "COUNT" | "DATE" | "CAST"
                    | "ROUND" | "LENGTH" | "SUBSTR" => "function",
                    _ => "plain",
                }
            }
            _ => "plain",
        };
        // Adjacent unstyled punctuation, names and whitespace need only one text span.
        if let Some((previous, chunk)) = pieces.last_mut()
            && *previous == class
        {
            *chunk = &sql[start - chunk.len()..i];
        } else {
            pieces.push((class, &sql[start..i]));
        }
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserves_original_text_and_escaped_sql_delimiters() {
        for sql in [
            "SELECT 'it''s -- not a comment' /* x */;",
            "SELECT \"A\"\"B\" FROM [T A];\n-- keep\n",
            "SELECT /* unfinished",
            "/*/",
        ] {
            let pieces = lex(sql);
            assert_eq!(
                pieces.iter().map(|(_, part)| *part).collect::<String>(),
                sql
            );
        }
        let pieces = lex("SELECT '--' FROM t");
        assert_eq!(pieces[0], ("keyword", "SELECT"));
        assert!(pieces.contains(&("string", "'--'")));
        assert!(!enabled("SELECT 'سلام'"));
        assert!(!enabled(&"-".repeat(16_385)));
    }
}
