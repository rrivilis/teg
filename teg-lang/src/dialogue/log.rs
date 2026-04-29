/// The dialogue log: a faithful, append-only record of every event on the
/// Phemic sheet.
///
/// "Faithful" means there are no silent rollbacks or optimistic entries.
/// If a permission was denied, a `Denied` entry appears. There is no entry
/// saying a permission was applied if it was not. The log is a verifiable
/// record of the full dialogue between Graphist and Interpreter.
///
/// This is important because the dialogical evaluation model treats inference
/// as a structured collaboration: the proof is not the end-state of the sheet
/// but the entire sequence of moves that produced it.
use crate::core::cut::CutMode;
use crate::core::pattern::MacroId;
use crate::core::sheet::{NodeId, RegionId};
use crate::core::tincture::Tincture;
use crate::dialogue::permissions::DenialReason;

// ── Entry types ───────────────────────────────────────────────────────────────

/// Classification of structural observations made during fixpoint scanning.
///
/// These are things the engine notices but cannot yet transform automatically —
/// either because the semantics require explicit Interpreter instruction, or
/// because the formal specification is still open (Phase 7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObservationKind {
    /// `verso_cut { recto_cut { G } }` with nothing between the cuts.
    ///
    /// This is NOT a cancellable double cut. Pending Phase 7 semantics:
    ///   `verso_cut { recto_cut { G } }` ≡ `◇_t(¬G)` — it is possible that not-G.
    /// Left in place by the fixpoint engine.
    MixedVersoRecto,

    /// `recto_cut { verso_cut { G } }` with nothing between the cuts.
    ///
    /// Pending Phase 7 semantics:
    ///   `recto_cut { verso_cut { G } }` ≡ `□_t(G)` — necessarily G.
    /// Left in place by the fixpoint engine.
    MixedRectoVerso,

    /// A Fur-class region contains nodes but has no Color-class reference edges.
    /// This means there are necessary propositions with no corresponding possibility
    /// claim. The iteration-bridge-audit rule flags these.
    /// Suggested fix: add an explicit ref edge or request modal derivation.
    StrandedNecessity,
}

/// Which of the four permissions (and their sub-variants) was attempted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionKind {
    Erasure,
    Insertion,
    Iteration,
    DeIteration,
    AddDoubleCut,
    RemoveDoubleCut,
    /// An explicit inference rule was requested by name.
    ApplyRule,
    /// The modal affirmation operation was applied.
    ModalAffirmation,
    /// A macro rewrite rule was applied (either auto-fired or Interpreter-requested).
    MacroApplication,
}

impl std::fmt::Display for PermissionKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PermissionKind::Erasure           => write!(f, "Erasure"),
            PermissionKind::Insertion         => write!(f, "Insertion"),
            PermissionKind::Iteration         => write!(f, "Iteration"),
            PermissionKind::DeIteration       => write!(f, "De-iteration"),
            PermissionKind::AddDoubleCut      => write!(f, "Add double-cut"),
            PermissionKind::RemoveDoubleCut   => write!(f, "Remove double-cut"),
            PermissionKind::ApplyRule         => write!(f, "Apply rule"),
            PermissionKind::ModalAffirmation  => write!(f, "Modal affirmation"),
            PermissionKind::MacroApplication  => write!(f, "Macro application"),
        }
    }
}

/// A single event in the dialogue.
#[derive(Debug)]
pub enum DialogueEntry {
    /// The Graphist inscribed a node onto the sheet.
    /// No license check — inscription is always permitted.
    Inscription {
        node_id:   NodeId,
        region_id: RegionId,
        tincture:  Tincture,
    },

    /// The Graphist added a new region (introduced a cut).
    RegionAdded {
        region_id: RegionId,
        parent_id: RegionId,
        tincture:  Tincture,
        cut:       CutMode,
    },

    /// The Graphist drew a cross-region reference edge.
    ReferenceEdgeAdded {
        src_node:        NodeId,
        src_tincture:    Tincture,
        tgt_node:        NodeId,
        tgt_tincture:    Tincture,
    },

    /// The Graphist inscribed a macro definition onto the sheet.
    /// No license check — macro inscription is always permitted.
    MacroInscribed {
        macro_id: MacroId,
        name:     String,
        tincture: Tincture,
    },

    /// A macro fired and rewrote a subgraph in the given region.
    ///
    /// Recorded once per match applied (not once per macro). A Fur-class macro
    /// that matches three subgraphs in one fixpoint pass produces three entries.
    MacroFired {
        macro_id:       MacroId,
        name:           String,
        region:         RegionId,
        nodes_removed:  usize,
        nodes_inserted: usize,
    },

    /// The Interpreter applied a permission. The sheet was modified.
    PermissionApplied {
        kind:     PermissionKind,
        region:   RegionId,
        tincture: Tincture,
    },

    /// The Interpreter's permission request was denied. The sheet is unchanged.
    /// A `Denied` entry is a faithful record that the attempt was made and failed.
    PermissionDenied {
        kind:   PermissionKind,
        reason: DenialReason,
    },

    /// The engine completed a fixpoint pass. No further permissions were auto-applicable.
    Fixpoint {
        /// How many auto-eliminations fired in this pass.
        auto_eliminations: usize,
        /// How many manual requests were processed in this pass.
        manual_processed: usize,
        /// Mixed-mode double-cut structures observed but left in place.
        /// These are semantically meaningful configurations (◇_t(¬G) or □_t(G))
        /// that cannot be simplified until Phase 7 modal affirmation rules land.
        mixed_mode_double_cuts: usize,
    },

    /// A structural observation: the engine noticed a noteworthy configuration
    /// during scanning that it cannot yet transform.
    ///
    /// Observations are recorded faithfully in the log so the full state of the
    /// sheet is visible, even for things the engine is not yet permitted to rewrite.
    Observation {
        kind:   ObservationKind,
        region: RegionId,
    },

    /// An inference rule fired and modified the sheet (or logged an observation).
    InferenceFired {
        rule_name: &'static str,
        regions:   Vec<RegionId>,
    },

    /// The Graphist applied modal affirmation: made the □_t(G) reading explicit
    /// by replacing a recto{verso{G}} structure with a Modal node.
    ModalAffirmation {
        outer_region: RegionId,
        tincture:     Tincture,
        node_id:      NodeId,
    },
}

// ── DialogueLog ───────────────────────────────────────────────────────────────

/// The append-only log of all dialogue events on a Phemic sheet.
pub struct DialogueLog {
    entries: Vec<DialogueEntry>,
}

impl DialogueLog {
    pub fn new() -> Self {
        Self { entries: Vec::new() }
    }

    pub fn push(&mut self, entry: DialogueEntry) {
        self.entries.push(entry);
    }

    pub fn entries(&self) -> &[DialogueEntry] {
        &self.entries
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    // ── Summary queries ───────────────────────────────────────────────────────

    pub fn applied_count(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| matches!(e, DialogueEntry::PermissionApplied { .. }))
            .count()
    }

    pub fn denied_count(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| matches!(e, DialogueEntry::PermissionDenied { .. }))
            .count()
    }

    pub fn inscription_count(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| matches!(e, DialogueEntry::Inscription { .. }))
            .count()
    }

    /// All denial reasons, in order of occurrence.
    pub fn denials(&self) -> Vec<&DenialReason> {
        self.entries
            .iter()
            .filter_map(|e| match e {
                DialogueEntry::PermissionDenied { reason, .. } => Some(reason),
                _ => None,
            })
            .collect()
    }

    pub fn observation_count(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| matches!(e, DialogueEntry::Observation { .. }))
            .count()
    }

    pub fn mixed_mode_double_cut_regions(&self) -> Vec<RegionId> {
        self.entries
            .iter()
            .filter_map(|e| match e {
                DialogueEntry::Observation { region, .. } => Some(*region),
                _ => None,
            })
            .collect()
    }

    /// All applied permission kinds, in order of occurrence.
    pub fn applied_kinds(&self) -> Vec<PermissionKind> {
        self.entries
            .iter()
            .filter_map(|e| match e {
                DialogueEntry::PermissionApplied { kind, .. } => Some(*kind),
                _ => None,
            })
            .collect()
    }

    pub fn inference_fired_count(&self) -> usize {
        self.entries.iter().filter(|e| matches!(e, DialogueEntry::InferenceFired { .. })).count()
    }

    pub fn modal_affirmation_count(&self) -> usize {
        self.entries.iter().filter(|e| matches!(e, DialogueEntry::ModalAffirmation { .. })).count()
    }

    pub fn macro_inscribed_count(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| matches!(e, DialogueEntry::MacroInscribed { .. }))
            .count()
    }

    pub fn macro_fired_count(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| matches!(e, DialogueEntry::MacroFired { .. }))
            .count()
    }
}

impl Default for DialogueLog {
    fn default() -> Self {
        Self::new()
    }
}
