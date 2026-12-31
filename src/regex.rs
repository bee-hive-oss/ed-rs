//! Basic regular expression matching and substitution.
//!
//! GNU ed 1.22.6 calls the C library regcomp and regexec. This crate has no
//! dependencies, so the engine is split into small files under src/regex/:
//! bracket expressions (class), intervals, a BRE parser, an ERE parser for
//! the -E flag, the flat form of a pattern (steps), the matcher that walks
//! it, and the ed side of regex.c (pattern, state, search, replace, subst).
//!
//! This file owns the public face: [`Regex`] and [`RegexError`]. The syntax
//! tree types are in `ast` and are shared by both parsers and `steps`.
//!
//! Matching works on `&str` and on whole characters, so a match never splits
//! a UTF-8 sequence. Offsets are byte offsets into the text.

#![allow(dead_code)]

pub mod ast;
pub mod bre_escape;
pub mod class;
pub mod interval;
pub mod matcher;
pub mod parse_bre;
pub mod parse_ere;
pub mod pattern;
pub mod replace;
pub mod search;
pub mod state;
pub mod steps;
pub mod subst;
pub mod subst_re;

use ast::Captures;

/// Failure from compiling a pattern. Message text is the glibc regerror
/// text that GNU ed 1.22.6 shows after `H` or `h`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegexError {
    BadPattern,
    BadCollate,
    BadClassName,
    TrailingBackslash,
    BadBackref,
    UnmatchedBracket,
    UnmatchedParen,
    UnmatchedBrace,
    BadInterval,
    TooBig,
    BadRange,
    BadRepeat,
    PrematureEnd,
    UnmatchedCloseParen,
}

impl RegexError {
    pub fn message(&self) -> &'static str {
        match self {
            Self::BadPattern => "Invalid regular expression",
            Self::BadCollate => "Invalid collation character",
            Self::BadClassName => "Invalid character class name",
            Self::TrailingBackslash => "Trailing backslash",
            Self::BadBackref => "Invalid back reference",
            Self::UnmatchedBracket => "Unmatched [, [^, [:, [., or [=",
            Self::UnmatchedParen => "Unmatched ( or \\(",
            Self::UnmatchedBrace => "Unmatched \\{",
            Self::BadInterval => "Invalid content of \\{\\}",
            Self::TooBig => "Regular expression too big",
            Self::BadRange => "Invalid range end",
            Self::BadRepeat => "Invalid preceding regular expression",
            Self::PrematureEnd => "Premature end of regular expression",
            // regcomp reports both unmatched parentheses as REG_EPAREN.
            Self::UnmatchedCloseParen => "Unmatched ( or \\(",
        }
    }
}

impl std::fmt::Display for RegexError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.message())
    }
}

impl std::error::Error for RegexError {}

/// A compiled pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Regex {
    steps: Vec<steps::Step>,
    nsub: usize,
    pub icase: bool,
}

impl Regex {
    /// Compile `pattern`: BRE when `extended` is false, ERE when true.
    ///
    /// Same as regcomp with REG_ICASE when `icase` and REG_EXTENDED when
    /// `extended`. Pick `parse_bre::parse_bre` or `parse_ere::parse_ere`.
    pub fn compile(pattern: &str, icase: bool, extended: bool) -> Result<Regex, RegexError> {
        let program = if extended {
            parse_ere::parse_ere(pattern, icase)?
        } else {
            parse_bre::parse_bre(pattern, icase)?
        };
        let steps = steps::compile(&program.root, icase)?;
        Ok(Regex { steps, nsub: program.nsub, icase })
    }

    /// Number of parenthesized groups (C re_nsub).
    pub fn nsub(&self) -> usize {
        self.nsub
    }

    /// Leftmost longest match in `text`, like regexec. Slot 0 is the whole
    /// match and slots 1..=nsub are the groups (None when a group did not
    /// take part). `notbol` is REG_NOTBOL: `^` does not match at offset 0.
    pub fn exec(&self, text: &str, notbol: bool) -> Option<Captures> {
        self.matcher(text, notbol).find()
    }

    /// True when [`Regex::exec`] finds a match (regexec with no captures).
    pub fn is_match(&self, text: &str) -> bool {
        let mut matcher = self.matcher(text, false);
        matcher.any = true;
        matcher.find().is_some()
    }

    fn matcher<'a>(&'a self, text: &'a str, notbol: bool) -> matcher::Matcher<'a> {
        matcher::Matcher::new(&self.steps, self.nsub, text, self.icase, notbol)
    }
}

/// Early placeholder kept so older callers still compile.
pub fn matches(_pattern: &str, _line: &str) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::Regex;
    #[test]
    fn compile_and_leftmost() {
        let re = Regex::compile(r"\(a\+\)", false, false).unwrap();
        assert_eq!(re.exec("baa", false).unwrap()[1], Some((1, 3)));
        assert!(Regex::compile("^a", false, false).unwrap().exec("a", true).is_none());
        let ere = Regex::compile("A+", true, true).unwrap();
        assert_eq!(ere.exec("xa", false).unwrap()[0], Some((1, 2)));
        assert!(Regex::compile("*", false, true).is_err());
    }

    fn bre(pattern: &str, text: &str) -> Vec<Option<&'static str>> {
        let text: &'static str = Box::leak(text.to_string().into_boxed_str());
        let re = Regex::compile(pattern, false, false).unwrap();
        let caps = re.exec(text, false).unwrap_or_default();
        caps.iter().map(|span| span.map(|(a, b)| &text[a..b])).collect()
    }

    #[test]
    fn the_longest_match_wins() {
        assert_eq!(bre(r"a\|ab", "xab"), [Some("ab")]);
        assert_eq!(bre(r"x*\|b", "b"), [Some("b")]);
        let whole = [Some("abcd"), Some("a"), Some("bcd"), Some("")];
        assert_eq!(bre(r"\(a\|ab\)\(c\|bcd\)\(d*\)", "abcd"), whole);
        assert_eq!(bre(r"\(a*\)\1", "aaaaa"), [Some("aaaa"), Some("aa")]);
        assert_eq!(bre(r"bc\|abcd", "xabcd"), [Some("abcd")]);
    }

    #[test]
    fn gnu_word_and_space_escapes() {
        assert_eq!(bre(r"\<bar\>", "foobar bar"), [Some("bar")]);
        assert!(bre(r"\<bar\>", "foobar bars").is_empty());
        assert!(bre(r"\bfoo\b", "foo_").is_empty());
        assert_eq!(bre(r"\w\+", "-- a_1 "), [Some("a_1")]);
        assert_eq!(bre(r"\W\S\s", "a -\tb"), [Some(" -\t")]);
        assert_eq!(bre(r"[[:space:]]", "a\u{b}b"), [Some("\u{b}")]);
        assert_eq!(bre(r"\`a\|a\'", "ba"), [Some("a")]);
        assert_eq!(bre(r"\Bb", "b ab"), [Some("b")]);
        assert!(bre(r"\<*a", "a").is_empty());
    }

    #[test]
    fn ignore_case_covers_classes_and_ranges() {
        let all = |pattern, text| {
            let re = Regex::compile(pattern, true, false).unwrap();
            re.exec(text, false).map(|caps| caps[0].unwrap())
        };
        assert_eq!(all("[[:upper:]]*", "aB"), Some((0, 2)));
        assert_eq!(all("[[:lower:]]*", "aB"), Some((0, 2)));
        assert_eq!(all("[A-z]*", "aB_"), Some((0, 2)));
        assert_eq!(all(r"\(a\)\1", "xaA"), Some((1, 3)));
    }

    /// Each of these lines overflowed the stack or ran without end.
    #[test]
    fn long_lines_and_nested_repeats_end() {
        let long = "a".repeat(100_000);
        assert_eq!(bre("a*$", &long)[0].map(str::len), Some(100_000));
        assert!(bre(r"\(a*\)*b", &long).is_empty());
        assert!(bre(r"\(a*\)*b\1", &long).is_empty());
        assert_eq!(bre(r"^\(.\)\1*$", &long)[1], Some("a"));
        assert!(bre(r"\(a\|aa\)*c", &long).is_empty());
    }
}
