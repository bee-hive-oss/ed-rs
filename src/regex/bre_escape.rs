//! Backslash pairs in a basic regular expression.
//!
//! glibc regcomp without REG_EXTENDED gives a backslash before some
//! characters a special meaning. parse_bre.rs calls [`classify_escape`] for
//! every backslash so the parser itself stays small.

#![allow(dead_code)]

use super::ast::{ClassItem, ClassSet, NamedClass, Node};
use super::RegexError;

/// What a backslash pair means in a BRE.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BreEscape {
    /// `\(`
    GroupOpen,
    /// `\)`
    GroupClose,
    /// `\|` (GNU extension)
    Alt,
    /// `\+` (GNU extension)
    Plus,
    /// `\?` (GNU extension)
    Question,
    /// `\{`, the start of an interval
    Interval,
    /// `\1` to `\9`
    Backref(usize),
    /// Any other character: a [`gnu_escape`] or taken literally (`\.` is a
    /// dot, `\n` is n).
    Literal(char),
}

/// Classify the character at `pos`, which follows a backslash.
///
/// `pos` past the end is TrailingBackslash. A digit 1 to 9 greater than
/// `closed` (the number of groups already closed) is BadBackref, matching
/// regcomp's REG_ESUBREG.
pub fn classify_escape(chars: &[char], pos: usize, closed: usize) -> Result<BreEscape, RegexError> {
    let Some(&c) = chars.get(pos) else {
        return Err(RegexError::TrailingBackslash);
    };
    Ok(match c {
        '(' => BreEscape::GroupOpen,
        ')' => BreEscape::GroupClose,
        '|' => BreEscape::Alt,
        '+' => BreEscape::Plus,
        '?' => BreEscape::Question,
        '{' => BreEscape::Interval,
        '1'..='9' => {
            let n = (c as u8 - b'0') as usize;
            if n > closed {
                return Err(RegexError::BadBackref);
            }
            BreEscape::Backref(n)
        }
        other => BreEscape::Literal(other),
    })
}

/// The GNU escapes that glibc gives both a BRE and an ERE: the word and
/// buffer anchors, `\w`, `\W`, `\s` and `\S`. None for any other character.
pub fn gnu_escape(c: char) -> Option<Node> {
    let items = match c {
        '<' | '>' | 'b' | 'B' | '`' | '\'' => return Some(Node::Edge(c)),
        'w' | 'W' => vec![ClassItem::Named(NamedClass::Alnum), ClassItem::Ch('_')],
        's' | 'S' => vec![ClassItem::Named(NamedClass::Space)],
        _ => return None,
    };
    Some(Node::Set(ClassSet { negate: c.is_ascii_uppercase(), items }))
}
