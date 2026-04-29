//! AST types for TEG-Lang surface syntax.
//!
//! The AST is a thin projection of the geometric Phemic sheet into a tree
//! structure suitable for a recursive descent parser. The lowerer in
//! `lower.rs` converts this into a live PropagationEngine.

use crate::core::tincture::Tincture;

/// The three canonical illocutionary modes of a sheet declaration.
/// Note: this mirrors `core::sheet::SheetMode` but is part of the AST layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SheetMode {
    Assertion,
    Question,
    Command,
}

/// A complete sheet declaration: the outermost structure of a TEG-Lang program.
#[derive(Debug, Clone)]
pub struct SheetDecl {
    pub mode: SheetMode,
    pub stmts: Vec<Stmt>,
}

// ── Pattern AST (for macros) ──────────────────────────────────────────────────

/// A node reference within a macro pattern — either a wildcard variable or
/// an exact name.
///
/// `$x` in the `.teg` source tokenizes as `PatternVar("x")` and becomes a
/// `PatternNodeRef::Var`. A bare identifier like `foo` becomes `PatternNodeRef::Name`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PatternNodeRef {
    /// `$x` — a wildcard that matches any node and binds it to variable `x`.
    Var(String),
    /// `foo` — matches only a Value node whose label is exactly `"foo"`.
    Name(String),
}

/// A statement within a macro LHS or RHS pattern.
///
/// Patterns are flat (no nested cuts) for Phase 8. Structural cut-level
/// pattern matching is reserved for a future phase.
#[derive(Debug, Clone)]
pub enum PatternStmt {
    /// A single node slot: `$x` (wildcard) or `foo` (literal).
    Node(PatternNodeRef),
    /// A predicate applied to a variable: `pred $x` or `pred foo`.
    Apply { pred: String, var: PatternNodeRef },
    /// An identity edge between two node refs: `$x -- $y`.
    IdentityEdge { src: PatternNodeRef, tgt: PatternNodeRef },
    /// A dependency edge between two node refs: `$x -> $y`.
    DepEdge { src: PatternNodeRef, tgt: PatternNodeRef },
}

/// A statement inscribed on the current region.
#[derive(Debug, Clone)]
pub enum Stmt {
    /// Single bare identifier → value node in current region.
    Node { name: String },

    /// `pred var` → Predicate node + Value node + Identity edge.
    /// (Peirce's line of identity: var is shared if it appears elsewhere.)
    Apply { pred: String, var: String },

    /// `verso_cut : tincture { body }` or `verso_cut { body }` (inherits parent tincture).
    VersoCut {
        tincture: Option<Tincture>,
        body: Vec<Stmt>,
    },

    /// `recto_cut : tincture { body }` or `recto_cut { body }` (inherits parent tincture).
    RectoCut {
        tincture: Option<Tincture>,
        body: Vec<Stmt>,
    },

    /// `region name : tincture { body }` — sugar for a named verso_cut with explicit tincture.
    /// The `_name` field is currently unused by the lowerer (Phase 4 limitation).
    Region {
        _name: String,
        tincture: Tincture,
        body: Vec<Stmt>,
    },

    /// `a -- b` — intra-region identity edge.
    IdentityEdge { src: String, tgt: String },

    /// `a -> b` — intra-region dependency edge.
    DepEdge { src: String, tgt: String },

    /// `a -ref-> b` — cross-region reference edge (deferred until all nodes defined).
    RefEdge { src: String, tgt: String },

    /// `macro name : tincture { lhs => rhs }` — a macro definition.
    ///
    /// Inscribed on the sheet by the Graphist. The `lhs` pattern is matched
    /// against subgraphs during fixpoint evaluation. On match, `rhs` replaces
    /// the matched subgraph. Variables shared between `lhs` and `rhs` are preserved.
    MacroDef {
        name:     String,
        tincture: Tincture,
        lhs:      Vec<PatternStmt>,
        rhs:      Vec<PatternStmt>,
    },
}
