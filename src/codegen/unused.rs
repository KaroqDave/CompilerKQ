//! Remove inline functions that nothing refers to, as gcc does. Headers
//! define many of them, and what they call may not exist in every program.

use std::ops::Range;

use super::Codegen;
use crate::ast::{Data, DataRef, FuncId};

/// Ranges of code in ascending order.
struct Removed(Vec<Range<usize>>);

impl Removed {
    /// Where code moves to, unless it is removed itself.
    fn moved(&self, at: usize) -> Option<usize> {
        let before = self.0.partition_point(|range| range.end <= at);
        if self.0.get(before).is_some_and(|range| range.start <= at) {
            return None;
        }
        Some(at - self.0[..before].iter().map(Range::len).sum::<usize>())
    }

    fn keep<T>(&self, list: &mut Vec<(usize, T)>) {
        list.retain_mut(|(at, _)| self.moved(*at).map(|to| *at = to).is_some());
    }
}

impl Codegen {
    /// Removes the functions of the list that no remaining code or data
    /// needs. Call after the last function.
    pub fn remove_unused(&mut self, inline: &[FuncId], data: &Data) {
        let mut candidates: Vec<_> = inline
            .iter()
            .filter_map(|&id| Some((self.funcs.get(id.0 as usize)?.clone()?, id)))
            .collect();
        if candidates.is_empty() {
            return;
        }
        candidates.sort_unstable_by_key(|(range, _)| range.start);

        let mut unused = vec![false; self.funcs.len()];
        for &(_, id) in &candidates {
            unused[id.0 as usize] = true;
        }
        let pointers = data.pointers.iter().chain(&data.thread.pointers);
        for &(_, target, _) in pointers {
            if let DataRef::Function(id) = target {
                if let Some(unused) = unused.get_mut(id.0 as usize) {
                    *unused = false;
                }
            }
        }
        // What an inline function refers to is needed only if it is.
        let mut inner = Vec::new();
        let addresses = self.asm.addresses.iter().filter_map(|&(at, target)| {
            let DataRef::Function(id) = target else {
                return None;
            };
            Some((at, id))
        });
        for (at, id) in self.calls.iter().copied().chain(addresses) {
            if !unused.get(id.0 as usize).is_some_and(|&unused| unused) {
                continue;
            }
            let i = candidates.partition_point(|(range, _)| range.end <= at);
            match candidates.get(i) {
                Some((range, user)) if range.start <= at => inner.push((*user, id)),
                _ => unused[id.0 as usize] = false,
            }
        }
        loop {
            let before = inner.len();
            inner.retain(|&(user, id)| {
                let wait = unused[user.0 as usize];
                unused[id.0 as usize] &= wait;
                wait
            });
            if inner.len() == before {
                break;
            }
        }

        candidates.retain(|&(_, id)| unused[id.0 as usize]);
        if candidates.is_empty() {
            return;
        }
        let removed = Removed(candidates.into_iter().map(|(range, _)| range).collect());
        let code = &mut self.asm.code;
        let mut end = removed.0[0].start;
        for (i, range) in removed.0.iter().enumerate() {
            let next = removed.0.get(i + 1).map_or(code.len(), |next| next.start);
            code.copy_within(range.end..next, end);
            end += next - range.end;
        }
        code.truncate(end);
        for (function, unused) in self.funcs.iter_mut().zip(unused) {
            *function = function.take().filter(|_| !unused).map(|range| {
                let start = removed.moved(range.start).expect("a remaining function");
                start..start + range.len()
            });
        }
        removed.keep(&mut self.calls);
        removed.keep(&mut self.asm.addresses);
        removed.keep(&mut self.lines);
        let functions = &self.funcs;
        self.label_offsets
            .retain(|_, (function, _)| functions[function.0 as usize].is_some());
    }
}
