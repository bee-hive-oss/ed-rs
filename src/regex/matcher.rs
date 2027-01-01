//! Find the leftmost match and, of the matches that start there, the
//! longest, as POSIX asks and regexec does.
//!
//! [`Matcher::simulate`] follows every way through the [`Step`]s at once, one
//! character at a time, so the time grows with the length of the line and
//! not with the number of ways to match it. A back reference depends on what
//! a group matched, so [`Matcher::backtrack`] tries the ways one by one for
//! those patterns. Neither one recurses.

#![allow(dead_code)]

use super::ast::Captures;
use super::class::fold;
use super::steps::Step;
use std::collections::HashSet;
use std::rc::Rc;

/// Most splits [`Matcher::backtrack`] remembers. Past this it may do work
/// twice, but it does not use up the memory.
const MAX_SEEN: usize = 1 << 21;

/// One search in one text.
pub struct Matcher<'a> {
    steps: &'a [Step],
    nsub: usize,
    text: &'a str,
    icase: bool,
    /// `^` does not match at offset 0 (REG_NOTBOL).
    notbol: bool,
    /// Stop at the first match found, even if a longer one could follow.
    pub any: bool,
}

/// Group spans on one way through the steps.
#[derive(Clone)]
struct Groups {
    now: Captures,
    /// `now` when a group last matched some text. glibc goes back to it when
    /// an optional group then matches the empty string, so `\(a*\)*` on "aa"
    /// leaves (0, 2) and not (2, 2).
    kept: Captures,
}

impl Groups {
    fn open(&mut self, n: usize, pos: usize) {
        self.now[n] = Some((pos, pos));
    }

    fn close(&mut self, n: usize, pos: usize, optional: bool) {
        let start = self.now[n].map_or(pos, |(start, _)| start);
        if start < pos {
            self.now[n] = Some((start, pos));
            self.kept.clone_from(&self.now);
        } else if optional && self.kept[n].is_some() {
            self.now.clone_from(&self.kept);
        }
    }
}

/// A place in the steps that waits for the next character.
struct Thread {
    at: usize,
    start: usize,
    groups: Rc<Groups>,
}

/// The best match so far.
struct Found {
    start: usize,
    end: usize,
    groups: Rc<Groups>,
}

impl<'a> Matcher<'a> {
    pub fn new(steps: &'a [Step], nsub: usize, text: &'a str, icase: bool, notbol: bool) -> Self {
        Matcher { steps, nsub, text, icase, notbol, any: false }
    }

    /// Slot 0 is the whole match, slots 1.. are the groups.
    pub fn find(&self) -> Option<Captures> {
        let mut named: Vec<usize> = Vec::new();
        for step in self.steps {
            if let Step::Backref(n) = step {
                named.push(*n);
            }
        }
        let found = if named.is_empty() {
            self.simulate(self.any)?
        } else {
            // `simulate` lets a back reference match any text, so the real
            // match cannot start before the one it finds.
            self.backtrack(self.simulate(true)?.start, &named)?
        };
        let mut caps = found.groups.now.clone();
        caps[0] = Some((found.start, found.end));
        Some(caps)
    }

    fn blank(&self) -> Rc<Groups> {
        let none = vec![None; self.nsub + 1];
        Rc::new(Groups { now: none.clone(), kept: none })
    }

    /// With `any` the match found is not the longest, and `start` is the
    /// first place where a match can still begin.
    fn simulate(&self, any: bool) -> Option<Found> {
        let blank = self.blank();
        let mut best: Option<Found> = None;
        // Threads in order of preference: earlier starts first.
        let (mut now, mut next) = (Vec::new(), Vec::new());
        let mut todo = Vec::new();
        // For each step, the last position it was reached at, plus 1. Only
        // the preferred way to a step can matter from there on.
        let mut seen = vec![0; self.steps.len()];
        let mut pos = 0;
        loop {
            if best.is_none() {
                let thread = Thread { at: 0, start: pos, groups: Rc::clone(&blank) };
                self.follow(thread, pos, &mut now, &mut best, &mut seen, &mut todo);
            }
            if let Some(best) = best.as_mut().filter(|_| any || now.is_empty()) {
                best.start = now.first().map_or(best.start, |first| best.start.min(first.start));
                break;
            }
            let Some(ch) = self.text[pos..].chars().next() else { break };
            pos += ch.len_utf8();
            for mut thread in now.drain(..) {
                if best.as_ref().is_some_and(|best| best.start < thread.start) {
                    break;
                }
                let step = &self.steps[thread.at];
                if matches!(step, Step::Backref(_)) || self.takes(step, ch) {
                    thread.at += usize::from(!matches!(step, Step::Backref(_)));
                    self.follow(thread, pos, &mut next, &mut best, &mut seen, &mut todo);
                }
            }
            std::mem::swap(&mut now, &mut next);
        }
        best
    }

    /// Take every step that needs no character. Threads that need one go to
    /// `out`, and a match goes to `best`.
    fn follow(
        &self,
        thread: Thread,
        pos: usize,
        out: &mut Vec<Thread>,
        best: &mut Option<Found>,
        seen: &mut [usize],
        todo: &mut Vec<(usize, Rc<Groups>)>,
    ) {
        let start = thread.start;
        todo.push((thread.at, thread.groups));
        while let Some((at, mut groups)) = todo.pop() {
            if seen[at] == pos + 1 {
                continue;
            }
            seen[at] = pos + 1;
            match &self.steps[at] {
                Step::Char(_) | Step::Any | Step::Set(_) => out.push(Thread { at, start, groups }),
                Step::Backref(_) => {
                    out.push(Thread { at, start, groups: Rc::clone(&groups) });
                    todo.push((at + 1, groups));
                }
                Step::Split(first, second) => {
                    todo.push((*second, Rc::clone(&groups)));
                    todo.push((*first, groups));
                }
                Step::Match => {
                    if best.as_ref().is_none_or(|best| start <= best.start) {
                        *best = Some(Found { start, end: pos, groups });
                    }
                }
                _ => {
                    if let Some(at) = self.pass(at, pos, &mut groups) {
                        todo.push((at, groups));
                    }
                }
            }
        }
    }

    /// `named` are the groups that back references name.
    fn backtrack(&self, from: usize, named: &[usize]) -> Option<Found> {
        let starts = self.text[from..].char_indices().map(|(i, _)| from + i);
        for start in starts.chain([self.text.len()]) {
            let mut best: Option<Found> = None;
            // What can follow a split depends on nothing but this, so one try
            // is enough.
            let mut seen = HashSet::new();
            let mut todo = vec![(0, start, self.blank())];
            while let Some((at, pos, mut groups)) = todo.pop() {
                let step = &self.steps[at];
                match step {
                    Step::Char(_) | Step::Any | Step::Set(_) => {
                        let ch = self.text[pos..].chars().next();
                        if let Some(ch) = ch.filter(|ch| self.takes(step, *ch)) {
                            todo.push((at + 1, pos + ch.len_utf8(), groups));
                        }
                    }
                    Step::Backref(n) => {
                        if let Some(end) = self.again(groups.now[*n], pos) {
                            todo.push((at + 1, end, groups));
                        }
                    }
                    Step::Split(first, second) => {
                        if seen.len() == MAX_SEEN {
                            seen.clear();
                        }
                        let spans: Vec<_> = named.iter().map(|n| groups.now[*n]).collect();
                        if seen.insert((at, pos, spans)) {
                            todo.push((*second, pos, Rc::clone(&groups)));
                            todo.push((*first, pos, groups));
                        }
                    }
                    Step::Match => {
                        if best.as_ref().is_none_or(|best| best.end < pos) {
                            best = Some(Found { start, end: pos, groups });
                        }
                        if self.any || pos == self.text.len() {
                            break;
                        }
                    }
                    _ => {
                        if let Some(at) = self.pass(at, pos, &mut groups) {
                            todo.push((at, pos, groups));
                        }
                    }
                }
            }
            if best.is_some() {
                return best;
            }
        }
        None
    }

    /// A step that needs no character: the step to go on at, or None when it
    /// does not hold at `pos`.
    fn pass(&self, at: usize, pos: usize, groups: &mut Rc<Groups>) -> Option<usize> {
        let holds = match &self.steps[at] {
            Step::Jump(to) => return Some(*to),
            Step::Open(n) => {
                Rc::make_mut(groups).open(*n, pos);
                true
            }
            Step::Close { group, optional } => {
                Rc::make_mut(groups).close(*group, pos, *optional);
                true
            }
            Step::Bol => pos == 0 && !self.notbol,
            Step::Eol => pos == self.text.len(),
            Step::Edge(kind) => self.edge(*kind, pos),
            _ => false,
        };
        holds.then_some(at + 1)
    }

    fn edge(&self, kind: char, pos: usize) -> bool {
        let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
        let before = self.text[..pos].chars().next_back().is_some_and(word);
        let after = self.text[pos..].chars().next().is_some_and(word);
        match kind {
            '<' => !before && after,
            '>' => before && !after,
            'b' => before != after,
            'B' => before == after,
            '`' => pos == 0,
            _ => pos == self.text.len(),
        }
    }

    fn takes(&self, step: &Step, ch: char) -> bool {
        match step {
            Step::Any => true,
            Step::Char(c) => fold(ch, self.icase) == *c,
            Step::Set(bits) => u8::try_from(ch)
                .is_ok_and(|byte| bits[usize::from(byte >> 6)] >> (byte & 63) & 1 == 1),
            _ => false,
        }
    }

    /// The end of the text of `span` when it stands at `pos` once more. None
    /// when it does not, or when the group did not take part.
    fn again(&self, span: Option<(usize, usize)>, pos: usize) -> Option<usize> {
        let (start, end) = span?;
        let mut rest = self.text[pos..].chars();
        for ch in self.text[start..end].chars() {
            if fold(rest.next()?, self.icase) != fold(ch, self.icase) {
                return None;
            }
        }
        Some(self.text.len() - rest.as_str().len())
    }
}
