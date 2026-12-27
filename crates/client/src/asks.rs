//! The numbers the ops of this client are asked of the world under. The
//! world answers an op by its number alone, so no two owners ever use one:
//! each counts through numbers of its own.

/// An owner that asks ops and hears their answers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Asker {
    Cells = 1,
    Parts = 2,
    Pets = 3,
}

/// How many askers there are: the step from one number of an asker's to its
/// next.
const ASKERS: u32 = 3;

impl Asker {
    /// The number after `last` of this asker's, its first after 0. Never 0,
    /// which asks for no answer.
    pub(crate) fn after(self, last: u32) -> u32 {
        match last {
            0 => self as u32,
            _ => last.checked_add(ASKERS).unwrap_or(self as u32),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_two_askers_ever_use_one_number() {
        let first = |asker: Asker| {
            let next = move |last: &u32| Some(asker.after(*last));
            std::iter::successors(Some(asker.after(0)), next).take(50)
        };
        let mut all: Vec<u32> = [Asker::Cells, Asker::Parts, Asker::Pets]
            .into_iter()
            .flat_map(first)
            .collect();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), 150);
        assert!(!all.contains(&0));
        assert_eq!(Asker::Parts.after(u32::MAX - 1), Asker::Parts.after(0));
    }
}
