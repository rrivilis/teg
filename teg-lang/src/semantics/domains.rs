use std::collections::HashSet;
use crate::core::tincture::Tincture;
use crate::semantics::frame::WorldId;

/// A propositional truth assignment for nodes in a tincture domain.
///
/// Phase 7 uses propositional semantics: each node label is either true or false
/// at each world. Full predicate semantics (vectors in V_t, tensor products for
/// cross-class bridge relations) are deferred to a post-Phase-7 research phase.
#[derive(Debug, Clone)]
pub struct Domain {
    pub tincture: Tincture,
    truths: HashSet<(String, WorldId)>,
}

impl Domain {
    pub fn new(tincture: Tincture) -> Self {
        Self {
            tincture,
            truths: HashSet::new(),
        }
    }

    pub fn assert_true(&mut self, label: impl Into<String>, world: WorldId) {
        self.truths.insert((label.into(), world));
    }

    pub fn holds(&self, label: &str, world: WorldId) -> bool {
        self.truths.contains(&(label.to_owned(), world))
    }

    pub fn all_true_at(&self, world: WorldId) -> Vec<&str> {
        self.truths
            .iter()
            .filter(|(_, w)| *w == world)
            .map(|(label, _)| label.as_str())
            .collect()
    }
}
