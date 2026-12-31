//! Stable grid sorting without rounding values to floating-point numbers.
use crate::CellValue;
use std::cmp::Ordering;

/// Compare grid cells for ascending presentation. Equal numeric values compare
/// equal across integer and decimal encodings, including signed zero.
///
/// NULL sorts first, then numbers, Unicode text, and hexadecimal blob strings.
/// Within numbers, NaN follows positive infinity. Invalid numeric payloads form
/// their own lexical group after NaN to keep mixed comparisons transitive.
pub fn compare_cells(a: &CellValue, b: &CellValue) -> Ordering {
    use CellValue::{Blob, Integer, Null, Real, Text};
    match (a, b) {
        (Null, Null) => Ordering::Equal,
        (Integer(x) | Real(x), Integer(y) | Real(y)) => compare_numbers(x, y),
        (Text(x), Text(y)) | (Blob(x), Blob(y)) => x.cmp(y),
        _ => kind(a).cmp(&kind(b)),
    }
}

fn kind(value: &CellValue) -> u8 {
    match value {
        CellValue::Null => 0,
        CellValue::Integer(_) | CellValue::Real(_) => 1,
        CellValue::Text(_) => 2,
        CellValue::Blob(_) => 3,
    }
}

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
enum Class {
    NegativeInfinity,
    Finite,
    PositiveInfinity,
    Nan,
    Invalid,
}

fn compare_numbers(a: &str, b: &str) -> Ordering {
    let left = Decimal::parse(a);
    let right = Decimal::parse(b);
    match (left, right) {
        (Ok(x), Ok(y)) => x.compare(&y),
        (Err(Class::Invalid), Err(Class::Invalid)) => a.cmp(b),
        (Err(x), Err(y)) => x.cmp(&y),
        (Err(x), Ok(_)) => x.cmp(&Class::Finite),
        (Ok(_), Err(y)) => Class::Finite.cmp(&y),
    }
}

struct Decimal<'a> {
    sign: i8,
    significant: &'a str,
    places: i128,
    exponent: &'a [u8],
    exponent_sign: i128,
}

fn split_sign(value: &str) -> (i8, &str) {
    if let Some(rest) = value.strip_prefix('-') {
        (-1, rest)
    } else {
        (1, value.strip_prefix('+').unwrap_or(value))
    }
}

impl<'a> Decimal<'a> {
    fn parse(value: &'a str) -> Result<Self, Class> {
        let (sign, unsigned) = split_sign(value);
        if unsigned.eq_ignore_ascii_case("inf") || unsigned.eq_ignore_ascii_case("infinity") {
            return Err(if sign < 0 {
                Class::NegativeInfinity
            } else {
                Class::PositiveInfinity
            });
        }
        if unsigned.eq_ignore_ascii_case("nan") {
            return Err(Class::Nan);
        }
        let (mantissa, exponent_sign, exponent) = match unsigned.split_once(['e', 'E']) {
            None => (unsigned, 1, ""),
            Some((mantissa, raw)) => {
                let (direction, digits) = split_sign(raw);
                if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(Class::Invalid);
                }
                (mantissa, direction, digits.trim_start_matches('0'))
            }
        };
        let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
        if (whole.is_empty() && fraction.is_empty())
            || !whole
                .bytes()
                .chain(fraction.bytes())
                .all(|b| b.is_ascii_digit())
        {
            return Err(Class::Invalid);
        }
        // Count the decimal places preceding the first significant digit, without
        // expanding an exponent or copying a potentially very large coefficient.
        let leading = whole
            .bytes()
            .chain(fraction.bytes())
            .take_while(|&b| b == b'0')
            .count();
        let significant = mantissa.trim_matches(['0', '.']);
        Ok(Self {
            sign: if significant.is_empty() { 0 } else { sign },
            significant,
            places: whole.len() as i128 - leading as i128,
            exponent: exponent.as_bytes(),
            exponent_sign: i128::from(exponent_sign),
        })
    }
    fn compare(&self, other: &Self) -> Ordering {
        let sign = self.sign.cmp(&other.sign);
        if sign != Ordering::Equal || self.sign == 0 {
            return sign;
        }
        let magnitude = self.compare_scale(other).then_with(|| {
            self.significant
                .bytes()
                .filter(|&b| b != b'.')
                .cmp(other.significant.bytes().filter(|&b| b != b'.'))
        });
        if self.sign < 0 {
            magnitude.reverse()
        } else {
            magnitude
        }
    }
    fn compare_scale(&self, other: &Self) -> Ordering {
        // Subtract the exponents one decimal digit at a time. Once their
        // difference exceeds both input lengths, no decimal-point offset can
        // reverse it. This also handles 10^100...0 versus 10^99...9 correctly.
        let mut difference = 0_i128;
        let width = self.exponent.len().max(other.exponent.len());
        for position in (0..width).rev() {
            difference = difference * 10 + self.digit(position) - other.digit(position);
            if difference.abs() > 2 * (isize::MAX as i128) + 2 {
                return difference.cmp(&0);
            }
        }
        (difference + self.places).cmp(&other.places)
    }
    fn digit(&self, position: usize) -> i128 {
        if position >= self.exponent.len() {
            return 0;
        }
        let digit = self.exponent[self.exponent.len() - 1 - position] - b'0';
        i128::from(digit) * self.exponent_sign
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn real(value: &str) -> CellValue {
        CellValue::Real(value.into())
    }
    fn int(value: &str) -> CellValue {
        CellValue::Integer(value.into())
    }
    #[test]
    fn exact_values_and_specials_have_consistent_order() {
        let ordered = [
            CellValue::Null,
            real("-Infinity"),
            real("-1e309"),
            int("-9223372036854775808"),
            real("-10.002"),
            real("-10.001"),
            int("-2"),
            real("-1e-500"),
            int("0"),
            real("1e-500"),
            real(".0099"),
            real("0.01001"),
            int("2"),
            int("10"),
            int("9007199254740992"),
            int("9007199254740993"),
            int("9223372036854775807"),
            real("9223372036854775807.00000000000000001"),
            real("1E309"),
            real("+inf"),
            real("NaN"),
            real(""),
            real("--1"),
            real("."),
            int("1e"),
            real("1e+Z"),
            real("2.1.0"),
            CellValue::Text("10".into()),
            CellValue::Text("2".into()),
            CellValue::Text("فارسی".into()),
            CellValue::Blob("00".into()),
            CellValue::Blob("FF".into()),
        ];
        for (i, a) in ordered.iter().enumerate() {
            for (j, b) in ordered.iter().enumerate() {
                assert_eq!(compare_cells(a, b), i.cmp(&j), "{a:?} vs {b:?}");
            }
        }
    }
    #[test]
    fn equivalent_encodings_are_ties() {
        for (a, b) in [
            ("-0.000E-9999", "+0"),
            ("-1.0200", "-00102e-2"),
            (".0001", "10e-5"),
            ("12.", "+0.12E+02"),
            ("-INF", "-Infinity"),
            ("-nan", "NaN"),
        ] {
            assert_eq!(compare_cells(&real(a), &real(b)), Ordering::Equal);
        }
        assert_eq!(compare_cells(&int("1200"), &real("12e2")), Ordering::Equal);
    }
    #[test]
    fn distant_digits_and_exponents_do_not_round_or_overflow() {
        let zeros = "0".repeat(5000);
        assert_eq!(
            compare_cells(&real(&format!("1.{zeros}1")), &int("1")),
            Ordering::Greater
        );
        let nines = "9".repeat(5000);
        assert_eq!(
            compare_cells(&real(&format!("1e1{zeros}")), &real(&format!("10e{nines}"))),
            Ordering::Equal
        );
        assert_eq!(
            compare_cells(
                &real(&format!("1e-1{zeros}")),
                &real(&format!("1e-{nines}"))
            ),
            Ordering::Less
        );
        assert_eq!(
            compare_cells(&real(&format!("1e{nines}")), &real("1e9999")),
            Ordering::Greater
        );
    }
}
