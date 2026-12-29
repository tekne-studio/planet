//! What comes after a build lands: whoever placed it walks through it, and
//! keeps it or takes it back in hand where it stood. Kept, the parts that
//! show a file it brought land one by one, each once the world holds all of
//! its files, so no part ever names a file the world lacks.

use std::collections::BTreeSet;

use client::{Host, PartRefusal, Seat};
use part::Part;
use serde::Serialize;

use crate::stand::Standing;

/// Parts of a build that stands, waiting for their files.
pub struct Waiting {
    seat: Seat,
    /// The change it landed as, `None` when it was these parts alone.
    landed: Option<u64>,
    /// The last change of the build: what lands next goes on with it.
    last: Option<u64>,
    /// Each with the files of its own the world is not known to hold.
    parts: Vec<(Part, BTreeSet<String>)>,
}

impl Waiting {
    /// `before` is where the changes stood as it began to land.
    pub fn of(seat: Seat, parts: Vec<Part>, before: u64, host: &Host<'_>) -> Waiting {
        let mark = host.history_mark();
        let landed = (mark != before).then_some(mark);
        let files = |part: Part| (part, part.shape.files().into_iter().collect());
        Waiting {
            seat,
            landed,
            last: landed,
            parts: parts.into_iter().map(files).collect(),
        }
    }

    /// The world holds a file.
    pub fn arrived(&mut self, name: &str) {
        for (_, lacks) in &mut self.parts {
            lacks.remove(name);
        }
    }

    /// Whether the build it is of still stands.
    pub fn stands(&self, host: &Host<'_>) -> bool {
        self.landed.is_none_or(|mark| host.stands(mark))
    }

    /// Lands the parts that lack nothing, each once.
    pub fn land(&mut self, host: &mut Host<'_>) {
        while let Some(at) = self.parts.iter().position(|(_, lacks)| lacks.is_empty()) {
            let part = self.parts[at].0;
            let placed = match self.last {
                Some(last) => host.place_after(last, self.seat, part),
                None => {
                    let placed = host.place_part(self.seat, part);
                    placed.map(|_| host.history_mark())
                }
            };
            match placed {
                Ok(mark) => self.last = Some(mark),
                // Another build is landing, or the world does not answer.
                Err(PartRefusal::Busy | PartRefusal::Level) => return,
                Err(_) => {}
            }
            self.parts.remove(at);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }

    /// The files it waits for.
    pub fn files(&self) -> impl Iterator<Item = &String> {
        self.parts.iter().flat_map(|(_, lacks)| lacks)
    }
}

/// A build that landed and is not kept yet, with what puts it in hand again.
pub struct Trial {
    pub standing: Standing,
    pub waiting: Waiting,
}

/// What a front end is told of a build that landed.
#[derive(Clone, Copy, PartialEq, Debug, Serialize)]
pub struct Tried {
    /// Whether it may be taken back in hand: nothing was changed here since,
    /// which taking it back would undo first.
    pub adjusts: bool,
}

impl Trial {
    pub fn state(&self, host: &Host<'_>) -> Tried {
        let last = host.history_mark();
        Tried {
            adjusts: self.waiting.landed.is_none_or(|mark| mark == last),
        }
    }

    /// Whether anything of it stands, to be taken back.
    pub fn landed(&self) -> bool {
        self.waiting.landed.is_some()
    }
}
