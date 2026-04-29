/// Subgraph patterns and macro definitions for TEG-Lang's Phase 8 macro system.
///
/// A **macro** is a rewrite rule inscribed on the Phemic sheet itself:
/// wherever the LHS pattern matches a subgraph in a region, the Interpreter
/// may (or, for Fur-class macros, must) replace it with the RHS pattern.
///
/// ## Tincture-sensitive firing
///
/// The tincture of the `MacroDef` governs the strength of the rule:
///
/// | Tincture class | Firing behaviour |
/// |---|---|
/// | Fur (necessity) | Auto-fires on every fixpoint pass — a necessary rule |
/// | Color (possibility) | Requires explicit `ApplyMacro` request — a possible rewrite |
/// | Metal (actuality) | Fires once on first match, then stops — a deterministic fact |
///
/// ## Macros as graph elements
///
/// Macros are data inscribed **on** the sheet, not external privileged code.
/// They appear in the dialogue log via `MacroInscribed` entries, carry a tincture
/// that governs their modal strength, and can in principle be subject to the four
/// inference permissions. A Graphist-inscribed macro rule becomes part of the
/// shared artifact — the Interpreter may apply or deny it, and the log records
/// faithfully what happened.
///
/// ## Variable sharing between LHS and RHS
///
/// A `PatternAtom::Var(name)` that appears in **both** the LHS and the RHS denotes
/// a **preserved** node: it is not removed from the region when the macro fires.
/// Only pure-LHS variables (not referenced by the RHS) are removed. This allows
/// macros to express transformations like "add a new dependency from $x to a
/// fresh node" without destroying $x.
use std::sync::atomic::{AtomicU64, Ordering};

use crate::core::sheet::{NodeId, NodeKind};
use crate::core::tincture::Tincture;

// ── MacroId ───────────────────────────────────────────────────────────────────

static NEXT_MACRO_ID: AtomicU64 = AtomicU64::new(1);

fn next_macro_id() -> u64 {
    NEXT_MACRO_ID.fetch_add(1, Ordering::Relaxed)
}

/// Opaque identity for a `MacroDef`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MacroId(u64);

impl MacroId {
    pub fn new() -> Self { Self(next_macro_id()) }
    pub fn from_raw(v: u64) -> Self { Self(v) }
    pub fn raw(self) -> u64 { self.0 }
}

impl Default for MacroId {
    fn default() -> Self { Self::new() }
}

// ── Pattern atoms ─────────────────────────────────────────────────────────────

/// A single node slot in a subgraph pattern.
///
/// `Var` slots match any node and bind the result to the variable name,
/// enabling shared variables between the LHS and RHS of a macro.
/// `Literal` slots match only nodes with the exact `kind` and `label`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PatternAtom {
    /// Wildcard: matches any node and binds it to the given variable name.
    /// A Var that appears in both the LHS and RHS denotes a preserved node.
    Var(String),
    /// Exact: the matched node must have exactly this kind and label.
    Literal { kind: NodeKind, label: String },
}

impl PatternAtom {
    /// Return the variable name if this is a `Var`, or `None` if it is a `Literal`.
    pub fn var_name(&self) -> Option<&str> {
        match self {
            PatternAtom::Var(v) => Some(v.as_str()),
            PatternAtom::Literal { .. } => None,
        }
    }
}

/// A node position within a subgraph pattern.
#[derive(Debug, Clone)]
pub struct PatternNode {
    /// 0-based index within this pattern. Used by `PatternEdge` to identify endpoints.
    pub index: usize,
    pub atom: PatternAtom,
}

/// An edge within a subgraph pattern.
///
/// Both endpoints are given as `PatternNode.index` values within the same pattern.
#[derive(Debug, Clone)]
pub struct PatternEdge {
    pub src_index: usize,
    pub tgt_index: usize,
    /// `true` = directed (Dependency edge); `false` = undirected (Identity line).
    pub directed: bool,
}

// ── SubgraphPattern ───────────────────────────────────────────────────────────

/// A small graph pattern: node slots (some concrete, some wildcard) plus edges.
///
/// Used as the LHS (what to match) and RHS (replacement template) of a `MacroDef`.
///
/// **LHS:** matched against actual subgraphs in a `Region`. A complete match
/// assigns every pattern-node index to a distinct actual `NodeId`.
///
/// **RHS:** instantiated from the LHS binding. Variable names that appeared in the
/// LHS resolve to the already-matched node IDs (preserving them). New variable
/// names or literals produce fresh nodes.
#[derive(Debug, Clone)]
pub struct SubgraphPattern {
    pub nodes: Vec<PatternNode>,
    pub edges: Vec<PatternEdge>,
}

impl SubgraphPattern {
    pub fn empty() -> Self {
        Self { nodes: Vec::new(), edges: Vec::new() }
    }

    /// A single-node pattern matching any node (wildcard variable `name`).
    pub fn single_var(name: impl Into<String>) -> Self {
        Self {
            nodes: vec![PatternNode { index: 0, atom: PatternAtom::Var(name.into()) }],
            edges: Vec::new(),
        }
    }

    /// A single-node pattern matching a Value node with exactly `label`.
    pub fn single_literal(label: impl Into<String>) -> Self {
        Self {
            nodes: vec![PatternNode {
                index: 0,
                atom: PatternAtom::Literal { kind: NodeKind::Value, label: label.into() },
            }],
            edges: Vec::new(),
        }
    }

    /// Collect all variable names referenced in this pattern (in index order).
    pub fn var_names(&self) -> Vec<&str> {
        self.nodes
            .iter()
            .filter_map(|n| n.atom.var_name())
            .collect()
    }

    /// True if this pattern has no nodes and no edges (trivially satisfied).
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }
}

// ── MacroBinding ─────────────────────────────────────────────────────────────

/// A successful LHS match: maps each LHS pattern-node index to the
/// actual `NodeId` in the sheet that it was matched against.
pub type MacroBinding = std::collections::HashMap<usize, NodeId>;

// ── MacroDef ──────────────────────────────────────────────────────────────────

/// A macro definition inscribed on the Phemic sheet.
///
/// Declares a rewrite rule of the form `lhs ⇒ rhs`. The `tincture` field
/// governs the modal strength of the rule (when and how it fires).
///
/// Variables (`PatternAtom::Var`) that appear in both `lhs` and `rhs` are
/// **preserved** nodes — they survive the rewrite and may gain or lose edges,
/// but their `NodeId` and region membership remain unchanged.
#[derive(Debug, Clone)]
pub struct MacroDef {
    pub id: MacroId,
    pub name: String,
    /// Tincture governs firing semantics.
    /// Fur → auto (necessary), Color → manual (possible), Metal → once (actual).
    pub tincture: Tincture,
    pub lhs: SubgraphPattern,
    pub rhs: SubgraphPattern,
}

impl MacroDef {
    pub fn new(
        name: impl Into<String>,
        tincture: Tincture,
        lhs: SubgraphPattern,
        rhs: SubgraphPattern,
    ) -> Self {
        Self {
            id: MacroId::new(),
            name: name.into(),
            tincture,
            lhs,
            rhs,
        }
    }

    /// True if this macro should auto-fire during fixpoint passes.
    /// Fur-class macros (Vair, PotentCounterPotent, Ermine) fire automatically
    /// because they represent necessary, unconditional transformations.
    pub fn is_auto_firing(&self) -> bool {
        use crate::core::tincture::TinctureClass;
        self.tincture.class() == TinctureClass::Fur
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::tincture::Tincture;

    #[test]
    fn macro_ids_are_unique() {
        let a = MacroId::new();
        let b = MacroId::new();
        assert_ne!(a, b);
    }

    #[test]
    fn pattern_var_name_extraction() {
        let p = SubgraphPattern {
            nodes: vec![
                PatternNode { index: 0, atom: PatternAtom::Var("x".into()) },
                PatternNode { index: 1, atom: PatternAtom::Literal { kind: NodeKind::Value, label: "foo".into() } },
                PatternNode { index: 2, atom: PatternAtom::Var("y".into()) },
            ],
            edges: Vec::new(),
        };
        let names = p.var_names();
        assert_eq!(names, vec!["x", "y"]);
    }

    #[test]
    fn fur_macro_is_auto_firing() {
        let m = MacroDef::new(
            "test",
            Tincture::Ermine,
            SubgraphPattern::empty(),
            SubgraphPattern::empty(),
        );
        assert!(m.is_auto_firing());
    }

    #[test]
    fn color_macro_is_not_auto_firing() {
        let m = MacroDef::new(
            "test",
            Tincture::Azure,
            SubgraphPattern::empty(),
            SubgraphPattern::empty(),
        );
        assert!(!m.is_auto_firing());
    }

    #[test]
    fn metal_macro_is_not_auto_firing() {
        let m = MacroDef::new(
            "test",
            Tincture::Argent,
            SubgraphPattern::empty(),
            SubgraphPattern::empty(),
        );
        assert!(!m.is_auto_firing());
    }
}
