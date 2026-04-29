//! AST → PropagationEngine lowerer.
//!
//! Converts a parsed `SheetDecl` into a live `PropagationEngine` by:
//! 1. Creating the appropriate PhemicSheet from the sheet mode.
//! 2. Walking the AST stmts and inscribing nodes/regions/edges via the engine's
//!    Graphist API.
//! 3. Resolving deferred cross-region reference edges after all nodes are defined.
//!
//! The lowerer enforces Peirce's line-of-identity semantics: a variable name
//! that appears multiple times in the same scope refers to the same node.
//! The `name_map` tracks this deduplication.

use std::collections::HashMap;

use crate::core::cut::CutMode;
use crate::core::pattern::{MacroDef, PatternAtom, PatternEdge, PatternNode, SubgraphPattern};
use crate::core::sheet::{Edge, Node, NodeId, NodeKind, RegionId};
use crate::core::tincture::Tincture;
use crate::dialogue::engine::PropagationEngine;
use crate::parser::ast::{PatternNodeRef, PatternStmt, SheetDecl, SheetMode, Stmt};

#[derive(Debug, Clone)]
pub struct LowerError {
    pub message: String,
}

impl std::fmt::Display for LowerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "lower error: {}", self.message)
    }
}

/// Maps node name → (NodeId, Tincture of the region it was inscribed in).
///
/// Implements Peirce's line-of-identity semantics:
/// - Same name within the **same tincture class** → same individual; reuse the node.
/// - Same name across **different tincture classes** → the same line of identity
///   threading through ontological layers. A new node is created in the new class
///   and an upward reference edge is auto-generated (Metal→Color or Color→Fur).
///   A warning is printed to stderr so the implicit bridge is visible.
///
/// The map always holds the **most recently inscribed** node for each name, so
/// subsequent uses in deeper or later regions see the node closest to their scope.
type NameMap = HashMap<String, (NodeId, Tincture)>;

pub fn lower(decl: SheetDecl) -> Result<PropagationEngine, LowerError> {
    use crate::core::sheet::PhemicSheet;

    let sheet = match decl.mode {
        SheetMode::Assertion => PhemicSheet::assertion(),
        SheetMode::Question  => PhemicSheet::interrogation(),
        SheetMode::Command   => PhemicSheet::destination(),
    };

    let mut engine = PropagationEngine::new(sheet);
    let root_id = engine.sheet.root.id;
    let root_tincture = engine.sheet.root.tincture;

    let mut name_map: NameMap = HashMap::new();
    let mut deferred_refs: Vec<(String, String)> = Vec::new();

    lower_stmts(
        &decl.stmts,
        root_id,
        root_tincture,
        &mut engine,
        &mut name_map,
        &mut deferred_refs,
    )?;

    // Resolve deferred cross-region reference edges.
    for (src_name, tgt_name) in deferred_refs {
        let (src_id, src_tincture) = name_map.get(&src_name).copied().ok_or_else(|| {
            LowerError {
                message: format!("ref edge source '{}' not found", src_name),
            }
        })?;
        let (tgt_id, tgt_tincture) = name_map.get(&tgt_name).copied().ok_or_else(|| {
            LowerError {
                message: format!("ref edge target '{}' not found", tgt_name),
            }
        })?;
        engine
            .graphist_add_reference(src_id, src_tincture, tgt_id, tgt_tincture)
            .map_err(|e| LowerError {
                message: format!("reference edge error: {}", e),
            })?;
    }

    Ok(engine)
}

fn lower_stmts(
    stmts: &[Stmt],
    region_id: RegionId,
    region_tincture: Tincture,
    engine: &mut PropagationEngine,
    name_map: &mut NameMap,
    deferred_refs: &mut Vec<(String, String)>,
) -> Result<(), LowerError> {
    for stmt in stmts {
        lower_stmt(stmt, region_id, region_tincture, engine, name_map, deferred_refs)?;
    }
    Ok(())
}

fn lower_stmt(
    stmt: &Stmt,
    region_id: RegionId,
    region_tincture: Tincture,
    engine: &mut PropagationEngine,
    name_map: &mut NameMap,
    deferred_refs: &mut Vec<(String, String)>,
) -> Result<(), LowerError> {
    match stmt {
        Stmt::Node { name } => {
            inscribe_with_bridge(name, region_id, region_tincture, engine, name_map)?;
        }

        Stmt::Apply { pred, var } => {
            // Resolve or create the variable node (line of identity).
            // Uses inscribe_with_bridge so a cross-class re-occurrence of `var`
            // generates an implicit upward ref edge rather than corrupting the graph.
            let var_id = inscribe_with_bridge(var, region_id, region_tincture, engine, name_map)?;

            // Predicates are always fresh — they are not lines of identity.
            let pred_node = Node::predicate(pred.clone());
            let pred_id = engine
                .graphist_inscribe(pred_node, region_id)
                .map_err(|e| LowerError { message: e.to_string() })?;

            // Link predicate to variable with an identity edge.
            let region = engine
                .sheet
                .find_region_mut(region_id)
                .ok_or_else(|| LowerError {
                    message: format!("region {:?} not found when inserting edge", region_id),
                })?;
            region.insert_edge(Edge::identity(pred_id, var_id));
        }

        Stmt::VersoCut { tincture, body } => {
            let t = tincture.unwrap_or(region_tincture);
            let child_id = engine
                .graphist_add_region(t, CutMode::Verso, region_id)
                .map_err(|e| LowerError { message: e.to_string() })?;
            lower_stmts(body, child_id, t, engine, name_map, deferred_refs)?;
        }

        Stmt::RectoCut { tincture, body } => {
            let t = tincture.unwrap_or(region_tincture);
            let child_id = engine
                .graphist_add_region(t, CutMode::Recto, region_id)
                .map_err(|e| LowerError { message: e.to_string() })?;
            lower_stmts(body, child_id, t, engine, name_map, deferred_refs)?;
        }

        Stmt::Region { _name: _, tincture, body } => {
            // Sugar for a named verso_cut with explicit tincture.
            let child_id = engine
                .graphist_add_region(*tincture, CutMode::Verso, region_id)
                .map_err(|e| LowerError { message: e.to_string() })?;
            lower_stmts(body, child_id, *tincture, engine, name_map, deferred_refs)?;
        }

        Stmt::IdentityEdge { src, tgt } => {
            let src_id = resolve_node(src, region_id, region_tincture, engine, name_map)?;
            let tgt_id = resolve_node(tgt, region_id, region_tincture, engine, name_map)?;
            let region = engine
                .sheet
                .find_region_mut(region_id)
                .ok_or_else(|| LowerError {
                    message: format!("region {:?} not found", region_id),
                })?;
            region.insert_edge(Edge::identity(src_id, tgt_id));
        }

        Stmt::DepEdge { src, tgt } => {
            let src_id = resolve_node(src, region_id, region_tincture, engine, name_map)?;
            let tgt_id = resolve_node(tgt, region_id, region_tincture, engine, name_map)?;
            let region = engine
                .sheet
                .find_region_mut(region_id)
                .ok_or_else(|| LowerError {
                    message: format!("region {:?} not found", region_id),
                })?;
            region.insert_edge(Edge::dependency(src_id, tgt_id));
        }

        Stmt::RefEdge { src, tgt } => {
            deferred_refs.push((src.clone(), tgt.clone()));
        }

        Stmt::MacroDef { name, tincture, lhs, rhs } => {
            let lhs_pattern = lower_pattern(lhs)?;
            let rhs_pattern = lower_pattern(rhs)?;
            let def = MacroDef::new(name.clone(), *tincture, lhs_pattern, rhs_pattern);
            engine.graphist_inscribe_macro(def);
        }
    }
    Ok(())
}

// ── Pattern lowering ──────────────────────────────────────────────────────────

/// Lower a `Vec<PatternStmt>` into a `SubgraphPattern`.
///
/// Assigns each unique node reference a stable index. The same `$x` or `foo`
/// referenced multiple times in the same pattern gets the same index, so that
/// edge statements correctly connect to the right pattern-node slot.
fn lower_pattern(stmts: &[PatternStmt]) -> Result<SubgraphPattern, LowerError> {
    // Map from a canonical node-ref string ("$x" or "foo") to its pattern index.
    let mut ref_to_index: HashMap<String, usize> = HashMap::new();
    let mut nodes: Vec<PatternNode> = Vec::new();
    let mut edges: Vec<PatternEdge> = Vec::new();

    let get_or_insert = |r: &PatternNodeRef, nodes: &mut Vec<PatternNode>, ref_to_index: &mut HashMap<String, usize>| -> usize {
        let key = match r {
            PatternNodeRef::Var(v)  => format!("${}", v),
            PatternNodeRef::Name(n) => n.clone(),
        };
        if let Some(&idx) = ref_to_index.get(&key) {
            return idx;
        }
        let idx = nodes.len();
        let atom = match r {
            PatternNodeRef::Var(v)  => PatternAtom::Var(v.clone()),
            PatternNodeRef::Name(n) => PatternAtom::Literal {
                kind:  NodeKind::Value,
                label: n.clone(),
            },
        };
        nodes.push(PatternNode { index: idx, atom });
        ref_to_index.insert(key, idx);
        idx
    };

    for stmt in stmts {
        match stmt {
            PatternStmt::Node(r) => {
                get_or_insert(r, &mut nodes, &mut ref_to_index);
            }
            PatternStmt::Apply { pred, var } => {
                // The predicate is a Literal; the variable is a Var or Name.
                let pred_key = pred.clone();
                let pred_idx = if let Some(&idx) = ref_to_index.get(&pred_key) {
                    idx
                } else {
                    let idx = nodes.len();
                    nodes.push(PatternNode {
                        index: idx,
                        atom:  PatternAtom::Literal { kind: NodeKind::Predicate, label: pred.clone() },
                    });
                    ref_to_index.insert(pred_key, idx);
                    idx
                };
                let var_idx = get_or_insert(var, &mut nodes, &mut ref_to_index);
                edges.push(PatternEdge { src_index: pred_idx, tgt_index: var_idx, directed: false });
            }
            PatternStmt::IdentityEdge { src, tgt } => {
                let si = get_or_insert(src, &mut nodes, &mut ref_to_index);
                let ti = get_or_insert(tgt, &mut nodes, &mut ref_to_index);
                edges.push(PatternEdge { src_index: si, tgt_index: ti, directed: false });
            }
            PatternStmt::DepEdge { src, tgt } => {
                let si = get_or_insert(src, &mut nodes, &mut ref_to_index);
                let ti = get_or_insert(tgt, &mut nodes, &mut ref_to_index);
                edges.push(PatternEdge { src_index: si, tgt_index: ti, directed: true });
            }
        }
    }

    Ok(SubgraphPattern { nodes, edges })
}

/// Resolve a name to a NodeId for an explicit edge declaration.
///
/// Used for `a -- b`, `a -> b` endpoints: look up the existing node, or
/// create a fresh one in the current region if not yet declared. No cross-class
/// bridging — edge endpoints are assumed to be already declared in the right
/// regions by the time the edge statement is reached.
fn resolve_node(
    name: &str,
    region_id: RegionId,
    region_tincture: Tincture,
    engine: &mut PropagationEngine,
    name_map: &mut NameMap,
) -> Result<NodeId, LowerError> {
    if let Some(&(id, _)) = name_map.get(name) {
        return Ok(id);
    }
    let node = Node::value(name);
    let id = engine
        .graphist_inscribe(node, region_id)
        .map_err(|e| LowerError { message: e.to_string() })?;
    name_map.insert(name.to_owned(), (id, region_tincture));
    Ok(id)
}

/// Inscribe a value node for a node declaration or predicate variable.
///
/// Implements Peirce's line-of-identity semantics across tincture classes:
///
/// - **Same class as existing entry**: return the existing NodeId unchanged.
///   The name refers to the same individual within its ontological domain.
///
/// - **Different class from existing entry**: create a new node in the current
///   region, auto-generate an upward reference edge (lower class → higher class),
///   update the name map to the new node, and print a warning to stderr.
///   This represents the same line of identity threading into a new ontological
///   layer — it is philosophically meaningful, not a naming error.
fn inscribe_with_bridge(
    name: &str,
    region_id: RegionId,
    region_tincture: Tincture,
    engine: &mut PropagationEngine,
    name_map: &mut NameMap,
) -> Result<NodeId, LowerError> {
    if let Some(&(existing_id, existing_tincture)) = name_map.get(name) {
        if existing_tincture.class() == region_tincture.class() {
            // Same ontological class — same line of identity within this domain.
            return Ok(existing_id);
        }

        // Different class: the same individual appears in a new ontological layer.
        // Emit a warning so the implicit bridge is always visible.
        eprintln!(
            "teg-lang: '{}' re-declared in {:?} region (previously {:?}) — \
             auto-generating upward ref edge (line of identity crosses ontological class)",
            name,
            region_tincture.class(),
            existing_tincture.class(),
        );

        let new_node = Node::value(name);
        let new_id = engine
            .graphist_inscribe(new_node, region_id)
            .map_err(|e| LowerError { message: e.to_string() })?;

        // Always orient the ref edge upward: lower class → higher class.
        let (from_id, from_t, to_id, to_t) =
            if existing_tincture.class() < region_tincture.class() {
                (existing_id, existing_tincture, new_id, region_tincture)
            } else {
                (new_id, region_tincture, existing_id, existing_tincture)
            };

        engine
            .graphist_add_reference(from_id, from_t, to_id, to_t)
            .map_err(|e| LowerError {
                message: format!("implicit ref edge for '{}': {}", name, e),
            })?;

        // Update name map to the newly inscribed node so subsequent uses
        // in this region (or deeper regions) resolve to the correct one.
        name_map.insert(name.to_owned(), (new_id, region_tincture));
        return Ok(new_id);
    }

    // First occurrence — inscribe fresh.
    let node = Node::value(name);
    let id = engine
        .graphist_inscribe(node, region_id)
        .map_err(|e| LowerError { message: e.to_string() })?;
    name_map.insert(name.to_owned(), (id, region_tincture));
    Ok(id)
}
