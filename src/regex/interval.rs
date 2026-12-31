//! Interval parser for `\{m,n\}` (BRE) and `{m,n}` (ERE).

#![allow(dead_code)]

use super::RegexError;

/// Largest repeat count glibc accepts (RE_DUP_MAX).
pub const DUP_MAX: u32 = 0x7fff;

/// Parse the inside of an interval.
///
/// `chars` is the whole pattern. `pos` is the index just after the opening
/// `\{` (or `{` when `extended`). Accept `m`, `m,`, `m,n` and, like glibc,
/// `,n` for `0,n`. On success return `(min, max, next)` where `max` is None
/// for `m,` and `next` is the index just after the closing `\}` (or `}`).
///
/// Errors: UnmatchedBrace when the pattern ends before the close,
/// BadInterval for a missing or non-digit count or `m > n`, and TooBig for
/// a count above [`DUP_MAX`].
pub fn parse_interval(
    chars: &[char],
    pos: usize,
    extended: bool,
) -> Result<(u32, Option<u32>, usize), RegexError> {
    let (mut min, mut i) = number(chars, pos, extended);
    let mut max = min;
    if chars.get(i) == Some(&',') && min.is_ok() {
        min = min.map(|n| Some(n.unwrap_or(0)));
        (max, i) = number(chars, i + 1, extended);
    }
    let (Ok(Some(min)), Ok(max), Some(next)) = (min, max, at_close(chars, i, extended)) else {
        let cut = i >= chars.len() || incomplete_close(chars, i, extended);
        return Err(if cut { RegexError::UnmatchedBrace } else { RegexError::BadInterval });
    };
    if max.is_some_and(|max| max < min) {
        return Err(RegexError::BadInterval);
    }
    if max.unwrap_or(min) > DUP_MAX {
        return Err(RegexError::TooBig);
    }
    Ok((min, max, next))
}

/// Read up to a comma, the close, or the end of the pattern, and return the
/// index there. `Ok(None)` is no count at all, `Err(())` anything that is not
/// a number. A count above [`DUP_MAX`] stays just above it.
fn number(chars: &[char], mut i: usize, extended: bool) -> (Result<Option<u32>, ()>, usize) {
    let mut n = Ok(None);
    while i < chars.len()
        && chars[i] != ','
        && at_close(chars, i, extended).is_none()
        && !incomplete_close(chars, i, extended)
    {
        n = match (n, chars[i].to_digit(10)) {
            (Ok(n), Some(d)) => Ok(Some((n.unwrap_or(0) * 10 + d).min(DUP_MAX + 1))),
            _ => Err(()),
        };
        // An escaped `}` does not close the interval of an ERE.
        i += if chars[i] == '\\' { 2 } else { 1 };
    }
    (n, i)
}

fn at_close(chars: &[char], i: usize, extended: bool) -> Option<usize> {
    if extended {
        (chars.get(i) == Some(&'}')).then_some(i + 1)
    } else if chars.get(i) == Some(&'\\') && chars.get(i + 1) == Some(&'}') {
        Some(i + 2)
    } else {
        None
    }
}

fn incomplete_close(chars: &[char], i: usize, extended: bool) -> bool {
    !extended && chars.get(i) == Some(&'\\') && chars.get(i + 1).is_none()
}

#[cfg(test)]
mod tests {
    use super::{parse_interval, DUP_MAX};
    use crate::regex::RegexError;

    fn chars(s: &str) -> Vec<char> {
        s.chars().collect()
    }

    #[test]
    fn m_mcomma_and_mn() {
        let c = chars(r"2\}");
        assert_eq!(parse_interval(&c, 0, false).unwrap(), (2, Some(2), 3));
        let c = chars(r"2,\}");
        assert_eq!(parse_interval(&c, 0, false).unwrap(), (2, None, 4));
        let c = chars("3,5}");
        assert_eq!(parse_interval(&c, 0, true).unwrap(), (3, Some(5), 4));
        let c = chars("0007}");
        assert_eq!(parse_interval(&c, 0, true).unwrap(), (7, Some(7), 5));
    }

    #[test]
    fn missing_close_bad_count_and_dup_max() {
        assert_eq!(parse_interval(&chars("2"), 0, true), Err(RegexError::UnmatchedBrace));
        assert_eq!(parse_interval(&chars("2,"), 0, true), Err(RegexError::UnmatchedBrace));
        assert_eq!(parse_interval(&chars(""), 0, true), Err(RegexError::UnmatchedBrace));
        assert_eq!(parse_interval(&chars("}"), 0, true), Err(RegexError::BadInterval));
        assert_eq!(parse_interval(&chars(",2}"), 0, true).unwrap(), (0, Some(2), 3));
        assert_eq!(parse_interval(&chars(",}"), 0, true).unwrap(), (0, None, 2));
        assert_eq!(parse_interval(&chars("2x"), 0, true), Err(RegexError::UnmatchedBrace));
        assert_eq!(parse_interval(&chars(r"2\}"), 0, true), Err(RegexError::UnmatchedBrace));
        assert_eq!(parse_interval(&chars("5,3}"), 0, true), Err(RegexError::BadInterval));
        assert_eq!(parse_interval(&chars("2a}"), 0, true), Err(RegexError::BadInterval));
        let big = format!("{},1}}", u64::from(DUP_MAX) + 1);
        assert_eq!(parse_interval(&chars(&big), 0, true), Err(RegexError::BadInterval));
        let big = format!("2,{}}}", u64::from(DUP_MAX) + 1);
        assert_eq!(parse_interval(&chars(&big), 0, true), Err(RegexError::TooBig));
        let ok = format!("{DUP_MAX}}}");
        assert_eq!(parse_interval(&chars(&ok), 0, true).unwrap().0, DUP_MAX);
    }
}
