//! Turn a parsed pattern into a flat list of steps for the matcher.
//!
//! The matcher walks this list instead of the tree, so its call depth does
//! not grow with the length of the line. A repeat is written out the way
//! glibc does it: `x\{2,4\}` is `x x` and then up to two optional `x`.

#![allow(dead_code)]

use super::ast::{ClassItem, ClassSet, NamedClass, Node};
use super::class::fold;
use super::RegexError;

/// Most steps one pattern may take. Nested intervals such as
/// `\(a\{9999\}\)\{9999\}` would otherwise use up the memory.
const MAX_STEPS: usize = 1 << 21;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// One character, in the form [`fold`] gives.
    Char(char),
    Any,
    /// One bit for each byte the bracket expression matches.
    Set([u64; 4]),
    Bol,
    Eol,
    /// See [`Node::Edge`].
    Edge(char),
    Open(usize),
    /// End of a group. `optional` when a repeat could also leave it out.
    Close { group: usize, optional: bool },
    Backref(usize),
    /// Go on at both steps. The groups come from the first one that leads
    /// to the longest match.
    Split(usize, usize),
    Jump(usize),
    Match,
}

/// Flatten `root`. Characters are folded to upper case when `icase`.
pub fn compile(root: &Node, icase: bool) -> Result<Vec<Step>, RegexError> {
    let mut b = Builder { steps: Vec::new(), icase };
    b.node(root, false)?;
    b.steps.push(Step::Match);
    Ok(b.steps)
}

struct Builder {
    steps: Vec<Step>,
    icase: bool,
}

impl Builder {
    fn node(&mut self, node: &Node, optional: bool) -> Result<(), RegexError> {
        if self.steps.len() > MAX_STEPS {
            return Err(RegexError::TooBig);
        }
        match node {
            Node::Empty => {}
            Node::Char(c) => self.steps.push(Step::Char(fold(*c, self.icase))),
            Node::Any => self.steps.push(Step::Any),
            Node::Set(set) => self.steps.push(Step::Set(bits(set, self.icase))),
            Node::Bol => self.steps.push(Step::Bol),
            Node::Eol => self.steps.push(Step::Eol),
            Node::Edge(c) => self.steps.push(Step::Edge(*c)),
            Node::Backref(n) => self.steps.push(Step::Backref(*n)),
            Node::Group(inner, n) => {
                self.steps.push(Step::Open(*n));
                self.node(inner, false)?;
                self.steps.push(Step::Close { group: *n, optional });
            }
            Node::Concat(parts) => {
                for part in parts {
                    self.node(part, false)?;
                }
            }
            Node::Alt(branches) => self.alt(branches)?,
            Node::Repeat { node, min, max } => self.repeat(node, *min, *max)?,
        }
        Ok(())
    }

    fn alt(&mut self, branches: &[Node]) -> Result<(), RegexError> {
        let mut jumps = Vec::new();
        for (i, branch) in branches.iter().enumerate() {
            if i + 1 == branches.len() {
                self.node(branch, false)?;
                break;
            }
            let split = self.split();
            self.node(branch, false)?;
            jumps.push(self.steps.len());
            self.steps.push(Step::Jump(0));
            self.skip_to_here(split);
        }
        let end = self.steps.len();
        for jump in jumps {
            self.steps[jump] = Step::Jump(end);
        }
        Ok(())
    }

    fn repeat(&mut self, node: &Node, min: u32, max: Option<u32>) -> Result<(), RegexError> {
        for _ in 0..min {
            let before = self.steps.len();
            self.node(node, false)?;
            if self.steps.len() == before {
                break; // More copies of nothing are still nothing.
            }
        }
        let Some(max) = max else {
            let split = self.split();
            self.node(node, true)?;
            // Not a jump back to `split`: after one empty round that step is
            // used up at this position, and the way out must stay open.
            let end = self.steps.len() + 1;
            self.steps.push(Step::Split(split + 1, end));
            self.skip_to_here(split);
            return Ok(());
        };
        let extra = max.saturating_sub(min) as usize;
        let first = self.steps.len();
        for _ in 0..extra {
            self.split();
        }
        for copy in (0..extra).rev() {
            // glibc marks only the first of these copies as optional.
            self.node(node, copy + 1 == extra)?;
            self.skip_to_here(first + copy);
        }
        Ok(())
    }

    /// Add a split that goes on at the next step. [`Self::skip_to_here`]
    /// fills in the other way.
    fn split(&mut self) -> usize {
        let at = self.steps.len();
        self.steps.push(Step::Split(at + 1, 0));
        at
    }

    fn skip_to_here(&mut self, split: usize) {
        self.steps[split] = Step::Split(split + 1, self.steps.len());
    }
}

fn bits(set: &ClassSet, icase: bool) -> [u64; 4] {
    let mut bits = [0; 4];
    for byte in 0..=u8::MAX {
        let ch = char::from(byte);
        let hit = set.items.iter().any(|item| match item {
            ClassItem::Ch(c) => fold(*c, icase) == fold(ch, icase),
            ClassItem::Range(a, b) => (*a..=*b).contains(&fold(ch, icase)),
            ClassItem::Named(NamedClass::Upper | NamedClass::Lower) if icase => {
                ch.is_ascii_alphabetic()
            }
            ClassItem::Named(name) => named(*name, ch),
        });
        if hit != set.negate {
            bits[usize::from(byte >> 6)] |= 1 << (byte & 63);
        }
    }
    bits
}

fn named(n: NamedClass, ch: char) -> bool {
    match n {
        NamedClass::Alnum => ch.is_ascii_alphanumeric(),
        NamedClass::Alpha => ch.is_ascii_alphabetic(),
        NamedClass::Blank => matches!(ch, ' ' | '\t'),
        NamedClass::Cntrl => ch.is_ascii_control(),
        NamedClass::Digit => ch.is_ascii_digit(),
        NamedClass::Graph => ch.is_ascii_graphic(),
        NamedClass::Lower => ch.is_ascii_lowercase(),
        NamedClass::Print => matches!(ch, ' '..='~'),
        NamedClass::Punct => ch.is_ascii_punctuation(),
        // C isspace. Rust's is_ascii_whitespace leaves out the vertical tab.
        NamedClass::Space => matches!(ch, ' ' | '\t'..='\r'),
        NamedClass::Upper => ch.is_ascii_uppercase(),
        NamedClass::Xdigit => ch.is_ascii_hexdigit(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::ast::Node::{self, Char, Concat, Empty, Group, Repeat};
    use super::super::matcher::Matcher;
    use super::super::{Regex, RegexError};
    use super::compile;

    fn rep(node: Node, min: u32, max: Option<u32>) -> Node {
        Repeat { node: Box::new(node), min, max }
    }

    fn end(node: &Node, text: &str) -> Option<(usize, Option<(usize, usize)>)> {
        let steps = compile(node, false).unwrap();
        let caps = Matcher::new(&steps, 1, text, false, false).find()?;
        assert_eq!(caps[0].unwrap().0, 0);
        Some((caps[0].unwrap().1, caps[1]))
    }

    #[test]
    fn greedy_and_empty() {
        assert_eq!(end(&rep(Char('a'), 0, None), "aaa").unwrap().0, 3);
        assert_eq!(end(&rep(Char('a'), 0, None), "baaa").unwrap().0, 0);
        assert!(end(&rep(Char('a'), 1, None), "").is_none());
        assert_eq!(end(&rep(Char('a'), 0, Some(1)), "aaa").unwrap().0, 1);
        assert_eq!(end(&rep(Char('é'), 0, None), "éé").unwrap().0, "éé".len());
        let star_a = Concat(vec![rep(Char('a'), 0, None), Char('a')]);
        assert_eq!(end(&star_a, "aaa").unwrap().0, 3);
        let bounded = rep(Char('a'), 2, Some(3));
        assert_eq!(end(&bounded, "aaaa").unwrap().0, 3);
        assert_eq!(end(&bounded, "aa").unwrap().0, 2);
        let leave = Concat(vec![rep(Char('a'), 2, Some(3)), Char('a')]);
        assert_eq!(end(&leave, "aaa").unwrap().0, 3);
        assert_eq!(end(&leave, "aaaa").unwrap().0, 4);
        let g = rep(Group(Box::new(rep(Char('a'), 0, None)), 1), 0, None);
        assert_eq!(end(&g, "aaa").unwrap(), (3, Some((0, 3))));
        assert_eq!(end(&g, "b").unwrap(), (0, Some((0, 0))));
        assert_eq!(end(&g, "").unwrap(), (0, Some((0, 0))));
        let gb = Concat(vec![g, Char('b')]);
        assert_eq!(end(&gb, "b").unwrap(), (1, Some((0, 0))));
        assert_eq!(end(&gb, "aaab").unwrap(), (4, Some((0, 3))));
        let two = rep(Group(Box::new(rep(Char('a'), 0, None)), 1), 2, Some(2));
        assert_eq!(end(&two, "aaa").unwrap(), (3, Some((3, 3))));
        assert_eq!(end(&two, "a").unwrap(), (1, Some((1, 1))));
        let empty2 = rep(Group(Box::new(Empty), 1), 2, Some(2));
        assert_eq!(end(&empty2, "x").unwrap(), (0, Some((0, 0))));
        let nested = rep(rep(Char('a'), 0, None), 0, None);
        assert_eq!(end(&nested, "aaa").unwrap().0, 3);
        let star_then = Concat(vec![
            rep(Group(Box::new(rep(Char('a'), 0, None)), 1), 0, None),
            Char('a'),
        ]);
        assert_eq!(end(&star_then, "aaa").unwrap(), (3, Some((0, 2))));
        // glibc goes back to the last round that matched some text, but only
        // when the empty round is the first optional one.
        let group = Group(Box::new(rep(Char('a'), 0, None)), 1);
        assert_eq!(end(&rep(group.clone(), 2, Some(3)), "aaa").unwrap(), (3, Some((0, 3))));
        assert_eq!(end(&rep(group, 2, Some(4)), "aaa").unwrap(), (3, Some((3, 3))));
    }

    #[test]
    fn too_many_steps_is_an_error() {
        let big = Regex::compile(r"\(a\{9999\}\)\{9999\}", false, false);
        assert_eq!(big.unwrap_err(), RegexError::TooBig);
        assert!(Regex::compile("a{0}{32767}{32767}{32767}", false, true).is_ok());
    }
}
