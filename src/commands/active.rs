//! The global-active list (GNU ed 1.22.6 global.c).
//!
//! C keeps line node pointers, which follow a line wherever it moves. ed-rs
//! keeps line numbers instead, so every arm that adds, deletes, or moves
//! lines while `isglobal` is set calls the matching hook below. That keeps
//! the numbers pointing at the same lines GNU ed would still visit.

#![allow(dead_code)]

use std::collections::VecDeque;

/// Lines still to visit, in buffer order. A command may add, delete, or move
/// lines, but the ones that stay in the list keep their order.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ActiveList {
    /// Line numbers, each too small by `shift` (wrapping). Commands mostly
    /// change lines near the current one, which moves all the others by the
    /// same number.
    lines: VecDeque<usize>,
    shift: usize,
}

impl ActiveList {
    /// Ports global.c `clear_active_list`: empty the list.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Ports global.c `set_active_node`: add line `addr` at the end. It must
    /// be below the lines already listed.
    pub fn push(&mut self, addr: usize) {
        self.lines.push_back(addr.wrapping_sub(self.shift));
    }

    /// Ports global.c `next_active_node`: take the next line number, or None
    /// when the list is used up.
    pub fn next(&mut self) -> Option<usize> {
        Some(self.lines.pop_front()?.wrapping_add(self.shift))
    }

    /// Listed lines before line `addr`.
    fn before(&self, addr: usize) -> usize {
        if self.lines.back().is_some_and(|n| n.wrapping_add(self.shift) < addr) {
            return self.lines.len(); // `m$` and the like, for every line.
        }
        self.lines.iter().take_while(|n| n.wrapping_add(self.shift) < addr).count()
    }

    /// `count` new lines were added after line `after`. Every listed line
    /// above `after` moves down by `count`. New lines are not added.
    pub fn on_insert(&mut self, after: usize, count: usize) {
        let stay = self.before(after + 1);
        if stay == self.lines.len() {
            return;
        }
        self.shift = self.shift.wrapping_add(count);
        for n in self.lines.range_mut(..stay) {
            *n = n.wrapping_sub(count);
        }
    }

    /// Lines `from..=to` were deleted. Ports global.c `unset_active_nodes`
    /// (those lines leave the list), and moves every listed line above `to`
    /// up by the number of deleted lines.
    pub fn on_delete(&mut self, from: usize, to: usize) {
        let stay = self.before(from);
        self.lines.drain(stay..self.before(to + 1));
        if stay == self.lines.len() {
            return;
        }
        let count = to + 1 - from;
        self.shift = self.shift.wrapping_sub(count);
        for n in self.lines.range_mut(..stay) {
            *n = n.wrapping_add(count);
        }
    }

    /// Lines `from..=to` moved after line `dest`, as in buffer.c
    /// `move_lines`. The moved lines leave the list (move_lines calls
    /// unset_active_nodes on them when isglobal). Other listed lines get the
    /// numbers they have after the move.
    pub fn on_move(&mut self, from: usize, to: usize, dest: usize) {
        let count = to + 1 - from;
        self.on_delete(from, to);
        self.on_insert(if dest > to { dest - count } else { dest.min(from - 1) }, count);
    }
}

#[cfg(test)]
mod tests {
    use super::ActiveList;

    fn list(xs: &[usize]) -> ActiveList {
        let mut a = ActiveList::default();
        for x in xs {
            a.push(*x);
        }
        a
    }

    fn rest(mut a: ActiveList) -> Vec<usize> {
        std::iter::from_fn(|| a.next()).collect()
    }

    #[test]
    fn visits_and_renumbers() {
        let mut a = list(&[1, 2, 3, 4, 5]);
        assert_eq!(a.next(), Some(1));
        a.on_delete(2, 3);
        assert_eq!(rest(a.clone()), [2, 3]);
        a.on_insert(2, 4);
        assert_eq!(rest(a.clone()), [2, 7]);
        a.on_delete(1, 1);
        assert_eq!(rest(a), [1, 6]);
        let mut b = list(&[1, 2, 3, 4, 5]);
        b.on_insert(1, 2);
        assert_eq!(rest(b), [1, 4, 5, 6, 7]);
        let mut c = list(&[1, 2, 3, 4, 5]);
        c.on_move(4, 5, 1);
        assert_eq!(rest(c), [1, 4, 5]);
        let mut d = list(&[1, 2, 3, 4, 5]);
        d.on_move(2, 3, 5);
        assert_eq!(rest(d), [1, 2, 3]);
        let mut e = list(&[1, 2, 3]);
        e.on_move(1, 2, 2);
        assert_eq!(rest(e.clone()), [3]);
        e.clear();
        assert!(e.next().is_none());
    }
}
