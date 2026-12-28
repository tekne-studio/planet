//! Who keeps what is built, from where this client stands: the same three
//! answers for the cells and for the parts.

/// The version a thing is held at that no world has said of it: the world
/// answers a look that names it with the thing as it stands now, or that it
/// stands no more. Never counted to, one change at a time.
pub(crate) const NO_VERSION: u64 = u64::MAX;

/// `L` is what this client knows of the world's keeping while it is linked.
#[derive(Default)]
pub(crate) enum Keeper<L> {
    /// This client alone: there is no world, and what is changed here stands.
    #[default]
    Alone,
    /// A world, which is asked for every change and says what stands.
    World(L),
    /// A world that does not answer. What was held of it stands as it was
    /// last seen, and nothing here changes it for good: when the world is
    /// back it says what stands now. Another run of it may be the one that
    /// answers, and a version counts one run's changes, so none is believed.
    Away,
}

impl<L> Keeper<L> {
    pub fn world(&self) -> Option<&L> {
        match self {
            Keeper::World(link) => Some(link),
            Keeper::Alone | Keeper::Away => None,
        }
    }

    pub fn world_mut(&mut self) -> Option<&mut L> {
        match self {
            Keeper::World(link) => Some(link),
            Keeper::Alone | Keeper::Away => None,
        }
    }

    pub fn is_alone(&self) -> bool {
        matches!(self, Keeper::Alone)
    }

    pub fn is_away(&self) -> bool {
        matches!(self, Keeper::Away)
    }
}
