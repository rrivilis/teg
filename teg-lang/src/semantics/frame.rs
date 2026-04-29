use std::collections::{HashMap, HashSet};
use crate::core::tincture::Tincture;

/// A world identifier in the Kripke structure.
/// Worlds are opaque unsigned integers scoped to a single AccessibilityFrame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WorldId(pub u64);

impl WorldId {
    pub fn new(id: u64) -> Self {
        Self(id)
    }
}

/// An accessibility frame for the multi-sorted Kripke structure underlying
/// TEG-Lang's modal semantics.
///
/// Each tincture has its own set of worlds and its own accessibility relation.
/// The three tincture classes correspond to three modal "layers":
///
///   Metal (actuality)  — a single actual world, or a small set of actual worlds
///   Color (possibility) — the accessible possible worlds from each actual world
///   Fur (necessity)    — the worlds accessible from ALL actual worlds
///
/// Cross-tincture accessibility (e.g., "which possible worlds are accessible
/// from world w in the actual domain") is encoded in `cross_access`.
#[derive(Debug, Clone, Default)]
pub struct AccessibilityFrame {
    /// Worlds belonging to each tincture domain.
    worlds: HashMap<Tincture, HashSet<WorldId>>,
    /// Intra-tincture accessibility: (from, to) pairs for each tincture.
    access: HashMap<Tincture, Vec<(WorldId, WorldId)>>,
    /// Cross-tincture accessibility: worlds in one tincture accessible from
    /// worlds in another. Key: (src_tincture, tgt_tincture).
    cross_access: HashMap<(Tincture, Tincture), Vec<(WorldId, WorldId)>>,
}

impl AccessibilityFrame {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_world(&mut self, t: Tincture, w: WorldId) {
        self.worlds.entry(t).or_default().insert(w);
    }

    pub fn add_access(&mut self, t: Tincture, from: WorldId, to: WorldId) {
        self.access.entry(t).or_default().push((from, to));
    }

    pub fn add_cross_access(
        &mut self,
        src_t: Tincture,
        from: WorldId,
        tgt_t: Tincture,
        to: WorldId,
    ) {
        self.cross_access
            .entry((src_t, tgt_t))
            .or_default()
            .push((from, to));
    }

    pub fn worlds_for(&self, t: Tincture) -> impl Iterator<Item = WorldId> + '_ {
        self.worlds
            .get(&t)
            .into_iter()
            .flat_map(|s| s.iter().copied())
    }

    pub fn accessible_from(
        &self,
        t: Tincture,
        from: WorldId,
    ) -> impl Iterator<Item = WorldId> + '_ {
        self.access
            .get(&t)
            .into_iter()
            .flat_map(move |v| {
                v.iter()
                    .filter(move |(f, _)| *f == from)
                    .map(|(_, to)| *to)
            })
    }

    pub fn cross_accessible_from(
        &self,
        src_t: Tincture,
        from: WorldId,
        tgt_t: Tincture,
    ) -> impl Iterator<Item = WorldId> + '_ {
        self.cross_access
            .get(&(src_t, tgt_t))
            .into_iter()
            .flat_map(move |v| {
                v.iter()
                    .filter(move |(f, _)| *f == from)
                    .map(|(_, to)| *to)
            })
    }

    /// Build a minimal frame with one actual world and standard S5 accessibility
    /// for possibility (all possible worlds accessible from all actual worlds).
    /// Useful as a default for evaluation without explicit frame construction.
    pub fn minimal() -> Self {
        let mut f = Self::new();
        let actual = WorldId(0);
        let poss_a = WorldId(1);
        let poss_b = WorldId(2);
        f.add_world(Tincture::Argent, actual);
        f.add_world(Tincture::Azure, poss_a);
        f.add_world(Tincture::Azure, poss_b);
        f.add_access(Tincture::Argent, actual, actual); // reflexive (T axiom)
        f.add_access(Tincture::Azure, poss_a, poss_a);
        f.add_access(Tincture::Azure, poss_a, poss_b);
        f.add_access(Tincture::Azure, poss_b, poss_a);
        f.add_access(Tincture::Azure, poss_b, poss_b);
        f.add_cross_access(Tincture::Argent, actual, Tincture::Azure, poss_a);
        f.add_cross_access(Tincture::Argent, actual, Tincture::Azure, poss_b);
        f
    }
}
