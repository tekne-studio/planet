//! The one history of what a hand changed: every change that landed, of
//! every owner, in the order it landed, taken back and put back as one list.
//! The owners hold the changes themselves, here and in the world; this holds
//! which owner each was of, so a hand undoes the last thing it did whatever
//! it was, a stroke of cells or a part moved.
//!
//! In a world, each owner's take back is an op of its own, and the world
//! keeps each owner's stack in the same order this does, since a session's
//! ops land in the order asked. A change the world refused leaves this
//! list by the number it was asked under, so the two stay in step.

/// A system of the core that holds changes a hand takes back.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Owner {
    Cells,
    Parts,
}

/// One change that landed: whose, and under what number it was asked of
/// the world, while it has not answered.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Entry {
    owner: Owner,
    /// A set of one part, by its name here: sets of one part in a row are
    /// one change, as the world counts them.
    set_of: Option<u64>,
    ask: Option<u32>,
    /// It goes on with the entry before it: they are one change.
    joins: bool,
    /// Its number among all that landed: no two are the same.
    count: u64,
}

/// What a hand may take back, the last change last, and put back.
#[derive(Default)]
pub struct History {
    done: Vec<Entry>,
    undone: Vec<Entry>,
    /// The number given last, and the one things stand at with every change
    /// here taken back.
    count: u64,
    oldest: u64,
}

/// Changes kept to take back: as many as the owners keep.
const HISTORY: usize = 100;

impl History {
    /// A change landed, of an owner, asked of the world under `ask` when
    /// there is a world.
    pub(crate) fn did(&mut self, owner: Owner, ask: Option<u32>) {
        self.record(Entry {
            owner,
            set_of: None,
            ask,
            joins: false,
            count: 0,
        });
    }

    /// The same, going on with the change that stands at `mark`: the two are
    /// taken back as one while nothing landed between them.
    pub(crate) fn did_after(&mut self, mark: u64, owner: Owner, ask: Option<u32>) {
        let joins = self.done.last().is_some_and(|last| last.count == mark);
        self.record(Entry {
            owner,
            set_of: None,
            ask,
            joins,
            count: 0,
        });
    }

    /// A change that took several of the owners' landed, whose each was, in
    /// order.
    pub(crate) fn did_all(&mut self, owners: &[Owner]) {
        for (at, &owner) in owners.iter().enumerate() {
            self.record(Entry {
                owner,
                set_of: None,
                ask: None,
                joins: at > 0,
                count: 0,
            });
        }
    }

    /// A part was set, by its name here: one change with the sets of the
    /// same part just before it.
    pub(crate) fn set(&mut self, part: u64, ask: Option<u32>) {
        if let Some(last) = self.done.last_mut()
            && last.set_of == Some(part)
        {
            self.count += 1;
            last.count = self.count;
            self.undone.clear();
            return;
        }
        self.record(Entry {
            owner: Owner::Parts,
            set_of: Some(part),
            ask,
            joins: false,
            count: 0,
        });
    }

    fn record(&mut self, entry: Entry) {
        self.undone.clear();
        self.count += 1;
        let count = self.count;
        self.done.push(Entry { count, ..entry });
        while self.done.len() > HISTORY {
            let joined = self.done.iter().skip(1).take_while(|entry| entry.joins);
            let oldest = joined.count();
            self.oldest = self.done[oldest].count;
            self.done.drain(..=oldest);
        }
    }

    /// The world refused the op asked under a number: a change it was is
    /// no change, and leaves the list.
    pub(crate) fn refused(&mut self, ask: u32) {
        self.done.retain(|entry| entry.ask != Some(ask));
        self.undone.retain(|entry| entry.ask != Some(ask));
    }

    /// Whose the last change to take back is, which moves to the ones to
    /// put back: each owner to ask, in order. Empty with none.
    pub(crate) fn take_back(&mut self) -> Vec<Owner> {
        let first = self.done.iter().rposition(|entry| !entry.joins);
        let change = self.done.drain(first.unwrap_or(0)..).rev();
        let from = self.undone.len();
        self.undone.extend(change);
        self.undone[from..]
            .iter()
            .map(|entry| entry.owner)
            .collect()
    }

    /// Whose the last change to put back is, which moves to the ones to
    /// take back.
    pub(crate) fn put_back(&mut self) -> Vec<Owner> {
        let from = self.done.len();
        while let Some(entry) = self.undone.pop() {
            self.done.push(entry);
            // The next begins with an entry that joins none.
            if self.undone.last().is_none_or(|next| !next.joins) {
                break;
            }
        }
        self.done[from..].iter().map(|entry| entry.owner).collect()
    }

    /// Whether there is a change to take back, and one to put back.
    pub fn state(&self) -> (bool, bool) {
        (!self.done.is_empty(), !self.undone.is_empty())
    }

    /// Where the changes stand now, as a number: the same one again says
    /// that all that landed since was taken back, or put back as it was.
    pub(crate) fn mark(&self) -> u64 {
        self.done.last().map_or(self.oldest, |last| last.count)
    }

    /// Whether the change that stood at `mark` when it landed stands still,
    /// asked before a hundred more land: one too old to take back does.
    pub(crate) fn stands(&self, mark: u64) -> bool {
        mark <= self.oldest || self.done.iter().any(|entry| entry.count == mark)
    }

    /// What the changes were made to is gone, and they go with it.
    pub(crate) fn clear(&mut self) {
        self.count += 1;
        self.oldest = self.count;
        self.done.clear();
        self.undone.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_of_every_owner_go_back_in_order_and_sets_of_a_part_are_one() {
        let mut history = History::default();
        history.did(Owner::Cells, Some(1));
        history.did(Owner::Parts, Some(2));
        history.set(7, None);
        history.set(7, None);
        history.set(9, None);
        assert_eq!(history.state(), (true, false));
        assert_eq!(history.take_back(), [Owner::Parts]);
        assert_eq!(
            history.take_back(),
            [Owner::Parts],
            "the two sets of 7 as one"
        );
        assert_eq!(history.take_back(), [Owner::Parts]);
        assert_eq!(history.take_back(), [Owner::Cells]);
        assert_eq!(history.take_back(), []);
        assert_eq!(history.put_back(), [Owner::Cells]);
        assert_eq!(history.state(), (true, true));
        // A new change forgets what was to put back.
        history.did(Owner::Parts, Some(3));
        assert_eq!(history.state(), (true, false));
        // Refused, a change leaves the list.
        history.refused(3);
        assert_eq!(history.take_back(), [Owner::Cells]);
    }

    #[test]
    fn the_mark_comes_back_when_the_changes_do_and_never_by_chance() {
        let mut history = History::default();
        history.set(7, None);
        let saved = history.mark();
        history.did_all(&[Owner::Cells, Owner::Parts]);
        assert_ne!(history.mark(), saved);
        history.take_back();
        assert_eq!(history.mark(), saved, "taken back");
        history.put_back();
        assert_ne!(history.mark(), saved);
        history.take_back();
        // The same part set again is one change with the last, and another
        // state.
        history.set(7, None);
        assert_ne!(history.mark(), saved);
        // So is another change in the place of one taken back.
        let before = history.mark();
        history.did(Owner::Cells, None);
        let first = history.mark();
        history.take_back();
        assert_eq!(history.mark(), before);
        history.did(Owner::Cells, None);
        assert_ne!(history.mark(), first);
        // With the oldest let go of, all taken back is not what was first.
        for _ in 0..2 * HISTORY {
            history.did(Owner::Cells, None);
        }
        while history.state().0 {
            history.take_back();
        }
        assert_ne!(history.mark(), before);
        let emptied = history.mark();
        history.clear();
        assert_ne!(history.mark(), emptied);
    }

    #[test]
    fn what_lands_after_a_change_goes_back_with_it_unless_another_came_between() {
        use Owner::{Cells, Parts};
        let mut history = History::default();
        history.did(Cells, None);
        history.did_all(&[Cells, Parts]);
        let build = history.mark();
        history.did_after(build, Parts, Some(1));
        let last = history.mark();
        history.did(Cells, None);
        history.did_after(last, Parts, None);
        assert!(history.stands(build));
        assert_eq!(history.take_back(), [Parts]);
        assert_eq!(history.take_back(), [Cells]);
        assert_eq!(history.take_back(), [Parts, Parts, Cells]);
        assert!(!history.stands(build));
        assert_eq!(history.put_back(), [Cells, Parts, Parts]);
        assert!(history.stands(build));
        // The world is gone, and what stood there stands.
        history.clear();
        assert!(history.stands(build));
    }

    #[test]
    fn a_change_of_several_owners_goes_back_and_comes_again_whole() {
        use Owner::{Cells, Parts};
        let mut history = History::default();
        history.did(Cells, None);
        history.did_all(&[Cells, Cells, Parts]);
        history.did(Parts, None);
        assert_eq!(history.take_back(), [Parts]);
        assert_eq!(history.take_back(), [Parts, Cells, Cells]);
        assert_eq!(history.take_back(), [Cells]);
        assert_eq!(history.state(), (false, true));
        assert_eq!(history.put_back(), [Cells]);
        assert_eq!(history.put_back(), [Cells, Cells, Parts]);
        assert_eq!(history.put_back(), [Parts]);
        assert_eq!(history.put_back(), []);
        // The oldest is let go of whole.
        for _ in 0..HISTORY - 1 {
            history.did(Cells, None);
        }
        assert!(!history.done[0].joins);
    }
}
