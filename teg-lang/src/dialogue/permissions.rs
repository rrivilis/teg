/// The four permissions of TEG-Lang, as pure functions on `&mut PhemicSheet`.
///
/// Each permission:
///   1. Checks its license condition against the current sheet state.
///   2. Either applies the transformation and returns `Applied`, or returns
///      `Denied(reason)` without modifying the sheet.
///
/// "Atomic" here means single-threaded all-or-nothing: the sheet is either
/// fully transformed or entirely unchanged. No partial writes. No silent retries.
/// Phase 3 will wrap this in a real synchronization primitive for concurrent
/// renderer access, but the semantic guarantee is already present.
///
/// Tincture sensitivity: the structural permission conditions (even/odd enclosure,
/// depth ordering) are tincture-independent. The *meaning* of what you erased,
/// inserted, or iterated is tincture-dependent, and is recorded in the log entry
/// for the semantic backend (Phase 6) to interpret. One exception: Permission 4
/// (double-cut) checks cut mode compatibility, which is intrinsically semantic.
use thiserror::Error;

use crate::core::cut::CutMode;
use crate::core::sheet::{Edge, Node, NodeId, PhemicSheet, Region, RegionId};
use crate::core::tincture::Tincture;

// ── Result types ──────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PermissionResult {
    /// The permission was licensed and applied.
    Applied {
        /// The region most directly affected (where the change occurred).
        region: RegionId,
        /// The tincture of that region — recorded for semantic interpretation.
        tincture: Tincture,
    },
    /// The license condition was not satisfied. The sheet is unchanged.
    Denied(DenialReason),
}

impl PermissionResult {
    pub fn is_applied(&self) -> bool {
        matches!(self, PermissionResult::Applied { .. })
    }
    pub fn is_denied(&self) -> bool {
        matches!(self, PermissionResult::Denied(_))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DenialReason {
    #[error("region {0:?} not found in the sheet")]
    RegionNotFound(RegionId),

    #[error("node {0:?} not found in region")]
    NodeNotFound(NodeId),

    #[error(
        "region {region_id:?} at depth {depth} is not evenly enclosed \
         (erasure requires even enclosure depth)"
    )]
    NotEvenlyEnclosed { region_id: RegionId, depth: usize },

    #[error(
        "region {region_id:?} at depth {depth} is not oddly enclosed \
         (insertion requires odd enclosure depth)"
    )]
    NotOddlyEnclosed { region_id: RegionId, depth: usize },

    #[error(
        "iteration destination at depth {dst_depth} is not deeper \
         than source at depth {src_depth}"
    )]
    IterationDestNotDeeper { src_depth: usize, dst_depth: usize },

    #[error(
        "de-iteration denied: no copy of this node (same label + kind) \
         exists at a shallower depth"
    )]
    DeIterationNoCopyAtShallowerDepth,

    #[error(
        "double-cut mode mismatch: outer cut is {outer:?}, inner cut is {inner:?}; \
         mixed-mode cuts do not cancel — they produce a modal affirmation"
    )]
    DoubleCutModeMismatch { outer: CutMode, inner: CutMode },

    #[error(
        "double-cut removal requires nothing between the two cuts; \
         the outer region has nodes, edges, or multiple children"
    )]
    DoubleCutNotEmpty,

    #[error("outer region does not have exactly one child cut region")]
    DoubleCutBadStructure,

    #[error(
        "iteration across a tincture-class boundary requires an explicit \
         reference edge connecting the source node to the destination region"
    )]
    TinctureBoundaryRequiresAnnotation,

    #[error("inference rule '{0}' not found in the rule registry")]
    RuleNotFound(String),

    #[error("modal affirmation failed: {0}")]
    ModalAffirmationFailed(String),

    #[error("macro {0:?} not found on this sheet")]
    MacroNotFound(crate::core::pattern::MacroId),

    #[error("macro '{0}' found no matches in region {1:?} — nothing to rewrite")]
    MacroNoMatchFound(String, crate::core::sheet::RegionId),
}

// ── Permission 1: Erasure ─────────────────────────────────────────────────────
//
// Any graph in an evenly-enclosed region may be erased.
//
// Semantics: weakening. On an Argent (Metal) region this removes an actual fact.
// On an Azure (Color) region it removes a logical possibility. The structural
// rule is identical; the ontological reading differs by tincture.

pub fn erase(
    sheet: &mut PhemicSheet,
    node_id: NodeId,
    region_id: RegionId,
) -> PermissionResult {
    // License check: even enclosure.
    let depth = match sheet.root.depth_of(region_id) {
        Some(d) => d,
        None => return PermissionResult::Denied(DenialReason::RegionNotFound(region_id)),
    };

    if !depth.is_multiple_of(2) {
        return PermissionResult::Denied(DenialReason::NotEvenlyEnclosed { region_id, depth });
    }

    // Apply: remove the node and all edges referencing it.
    let region = sheet.root.find_mut(region_id).unwrap(); // safe: depth check succeeded

    if region.remove_node_direct(node_id).is_none() {
        return PermissionResult::Denied(DenialReason::NodeNotFound(node_id));
    }

    let tincture = region.tincture;

    // Remove intra-region edges that touched the erased node.
    region.edges.retain(|e| e.src() != node_id && e.tgt() != node_id);

    // Remove cross-region reference edges that touched the erased node.
    sheet.cross_edges.retain(|e| e.src != node_id && e.tgt != node_id);

    PermissionResult::Applied { region: region_id, tincture }
}

// ── Permission 2: Insertion ───────────────────────────────────────────────────
//
// Any graph may be inserted into an oddly-enclosed region.
//
// Semantics: strengthening under negation. Inserting into an odd-depth region
// strengthens the denial that region represents — adding more to what is denied
// makes the denial stronger (you're claiming more is impossible/false).

pub fn insert(sheet: &mut PhemicSheet, node: Node, region_id: RegionId) -> PermissionResult {
    // License check: odd enclosure.
    let depth = match sheet.root.depth_of(region_id) {
        Some(d) => d,
        None => return PermissionResult::Denied(DenialReason::RegionNotFound(region_id)),
    };

    if depth.is_multiple_of(2) {
        return PermissionResult::Denied(DenialReason::NotOddlyEnclosed { region_id, depth });
    }

    let region = sheet.root.find_mut(region_id).unwrap(); // safe: depth check succeeded
    let tincture = region.tincture;
    region.insert_node(node);

    PermissionResult::Applied { region: region_id, tincture }
}

// ── Permission 3: Iteration ───────────────────────────────────────────────────
//
// A copy of a graph may be moved from a region into a more deeply enclosed region.
//
// The copy gets a new NodeId — it is a new inscription, semantically distinct
// from the original. The original remains at its depth. The copy is governed by
// the tincture of the destination region.
//
// Cross-tincture-class iteration requires an explicit reference edge from the
// source node: you cannot iterate an actual fact into a modal domain without
// an explicit ontological bridge. This is enforced structurally here; the full
// semantics of the bridge relation is a Phase 6 concern.

pub fn iterate(
    sheet: &mut PhemicSheet,
    node_id: NodeId,
    src_region_id: RegionId,
    dst_region_id: RegionId,
) -> PermissionResult {
    let src_depth = match sheet.root.depth_of(src_region_id) {
        Some(d) => d,
        None => return PermissionResult::Denied(DenialReason::RegionNotFound(src_region_id)),
    };
    let dst_depth = match sheet.root.depth_of(dst_region_id) {
        Some(d) => d,
        None => return PermissionResult::Denied(DenialReason::RegionNotFound(dst_region_id)),
    };

    // License check: destination must be strictly deeper than source.
    if dst_depth <= src_depth {
        return PermissionResult::Denied(DenialReason::IterationDestNotDeeper {
            src_depth,
            dst_depth,
        });
    }

    // Cross-tincture-class check: if moving across class boundaries, a reference
    // edge must already connect the source node to the destination tincture class.
    let src_class = sheet.root.find(src_region_id).unwrap().tincture.class();
    let dst_class = sheet.root.find(dst_region_id).unwrap().tincture.class();

    if src_class != dst_class {
        let has_bridge = sheet.cross_edges.iter().any(|e| {
            (e.src == node_id && e.src_tincture.class() == src_class
                && e.tgt_tincture.class() == dst_class)
                || (e.tgt == node_id && e.tgt_tincture.class() == src_class
                    && e.src_tincture.class() == dst_class)
        });
        if !has_bridge {
            return PermissionResult::Denied(DenialReason::TinctureBoundaryRequiresAnnotation);
        }
    }

    // Locate the original node.
    let original = match sheet
        .root
        .find(src_region_id)
        .and_then(|r| r.nodes.iter().find(|n| n.id == node_id))
    {
        Some(n) => n.clone(),
        None => return PermissionResult::Denied(DenialReason::NodeNotFound(node_id)),
    };

    // Create the copy with a fresh ID.
    let copy = Node::new(original.kind, original.label);
    let dst_tincture = sheet.root.find(dst_region_id).unwrap().tincture;

    sheet.root.find_mut(dst_region_id).unwrap().insert_node(copy);

    PermissionResult::Applied { region: dst_region_id, tincture: dst_tincture }
}

// ── Permission 3b: De-iteration ───────────────────────────────────────────────
//
// A node may be removed from a region if a copy (same label + kind) exists at
// a shallower depth. De-iteration is the inverse of iteration: it removes a
// redundant copy that could have been placed there by iteration.

pub fn deiterate(
    sheet: &mut PhemicSheet,
    node_id: NodeId,
    region_id: RegionId,
) -> PermissionResult {
    let target_depth = match sheet.root.depth_of(region_id) {
        Some(d) => d,
        None => return PermissionResult::Denied(DenialReason::RegionNotFound(region_id)),
    };

    // Find the node's label and kind for copy-checking.
    let (node_label, node_kind) = {
        let region = match sheet.root.find(region_id) {
            Some(r) => r,
            None => return PermissionResult::Denied(DenialReason::RegionNotFound(region_id)),
        };
        match region.nodes.iter().find(|n| n.id == node_id) {
            Some(n) => (n.label.clone(), n.kind),
            None => return PermissionResult::Denied(DenialReason::NodeNotFound(node_id)),
        }
    };

    // License check: a copy must exist at strictly shallower depth.
    let has_copy = sheet
        .root
        .all_regions_with_depth()
        .iter()
        .any(|(r, d)| {
            *d < target_depth
                && r.nodes.iter().any(|n| n.label == node_label && n.kind == node_kind)
        });

    if !has_copy {
        return PermissionResult::Denied(DenialReason::DeIterationNoCopyAtShallowerDepth);
    }

    // Apply.
    let region = sheet.root.find_mut(region_id).unwrap();
    let tincture = region.tincture;
    region.remove_node_direct(node_id);
    region.edges.retain(|e| e.src() != node_id && e.tgt() != node_id);
    sheet.cross_edges.retain(|e| e.src != node_id && e.tgt != node_id);

    PermissionResult::Applied { region: region_id, tincture }
}

// ── Permission 4: Double-cut removal ─────────────────────────────────────────
//
// A pair of cuts with nothing between them may be removed.
//
// Structural conditions:
//   - The outer region has no nodes or edges of its own (nothing between cuts).
//   - The outer region has exactly one child (the inner cut).
//   - Both cuts have the same mode (Verso–Verso or Recto–Recto).
//
// Mixed-mode pairs (Verso–Recto or Recto–Verso) do NOT cancel — they produce a
// modal affirmation. This is intentional and is not an error; it is just not
// this permission. See DESIGN.md Part III for the full semantics.
//
// Effect: the inner cut's content (nodes, edges, children) is promoted to the
// parent of the outer cut. The two cut regions are removed from the tree.

pub fn remove_double_cut(sheet: &mut PhemicSheet, outer_id: RegionId) -> PermissionResult {
    // Collect everything we need before mutating.
    let (_outer_mode, outer_tincture, inner_children, inner_nodes, inner_edges) = {
        let outer = match sheet.root.find(outer_id) {
            Some(r) => r,
            None => return PermissionResult::Denied(DenialReason::RegionNotFound(outer_id)),
        };

        let outer_mode = match outer.cut {
            Some(m) => m,
            // The root region has no cut — it cannot be an outer of a double cut.
            None => return PermissionResult::Denied(DenialReason::DoubleCutBadStructure),
        };

        // Nothing between the cuts: outer must be empty except for the inner cut.
        if !outer.nodes.is_empty() || !outer.edges.is_empty() || outer.children.len() != 1 {
            return PermissionResult::Denied(DenialReason::DoubleCutNotEmpty);
        }

        let inner = &outer.children[0];
        let inner_mode = match inner.cut {
            Some(m) => m,
            None => return PermissionResult::Denied(DenialReason::DoubleCutBadStructure),
        };

        // Mode compatibility: same mode cancels; mixed mode does not.
        if !outer_mode.cancels_with(inner_mode) {
            return PermissionResult::Denied(DenialReason::DoubleCutModeMismatch {
                outer: outer_mode,
                inner: inner_mode,
            });
        }

        (
            outer_mode,
            outer.tincture,
            inner.children.clone(),
            inner.nodes.clone(),
            inner.edges.clone(),
        )
    };

    // Splice: remove outer from its parent, promote inner's contents in its place.
    let spliced = splice_double_cut(
        &mut sheet.root,
        outer_id,
        inner_children,
        inner_nodes,
        inner_edges,
    );

    if spliced {
        PermissionResult::Applied { region: outer_id, tincture: outer_tincture }
    } else {
        // outer_id was not found as a child of any region — it may be the root.
        PermissionResult::Denied(DenialReason::RegionNotFound(outer_id))
    }
}

/// Recursive tree splice for double-cut removal.
///
/// Finds the region whose child is `outer_id`, removes it, and promotes the
/// inner cut's contents (nodes, edges, sub-regions) into the parent.
fn splice_double_cut(
    current: &mut Region,
    outer_id: RegionId,
    inner_children: Vec<Region>,
    inner_nodes: Vec<Node>,
    inner_edges: Vec<Edge>,
) -> bool {
    if let Some(pos) = current.children.iter().position(|c| c.id == outer_id) {
        // Found the parent. Remove the outer cut.
        current.children.remove(pos);
        // Insert the inner cut's children at the same position.
        for (offset, child) in inner_children.into_iter().enumerate() {
            current.children.insert(pos + offset, child);
        }
        // Promote the inner cut's nodes and edges to this level.
        current.nodes.extend(inner_nodes);
        current.edges.extend(inner_edges);
        return true;
    }

    // Not at this level — recurse.
    // We clone before passing so we can try each child branch if earlier ones fail.
    for child in &mut current.children {
        if splice_double_cut(
            child,
            outer_id,
            inner_children.clone(),
            inner_nodes.clone(),
            inner_edges.clone(),
        ) {
            return true;
        }
    }
    false
}

// ── Permission 4: Double-cut addition ────────────────────────────────────────
//
// A double cut of the given mode may be drawn around the entire current content
// of a region. The region's nodes, edges, and sub-regions are moved into the
// inner cut; the outer and inner cuts are empty and nested.
//
// This is the identity transformation: the sheet is semantically unchanged
// (by the double-cut cancellation law), but the tree gains two new levels.
// Useful for setting up subsequent transformations that require depth.

pub fn add_double_cut(
    sheet: &mut PhemicSheet,
    region_id: RegionId,
    mode: CutMode,
) -> PermissionResult {
    let region = match sheet.root.find_mut(region_id) {
        Some(r) => r,
        None => return PermissionResult::Denied(DenialReason::RegionNotFound(region_id)),
    };

    let tincture = region.tincture;

    // Take the current content of the region.
    let nodes    = std::mem::take(&mut region.nodes);
    let edges    = std::mem::take(&mut region.edges);
    let children = std::mem::take(&mut region.children);

    // Inner cut: holds the original content.
    let mut inner = Region::new(tincture, mode);
    inner.nodes    = nodes;
    inner.edges    = edges;
    inner.children = children;

    // Outer cut: contains only the inner cut (nothing between the cuts).
    let mut outer = Region::new(tincture, mode);
    outer.children.push(inner);

    // The region now contains only the outer cut.
    region.children.push(outer);

    PermissionResult::Applied { region: region_id, tincture }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::cut::CutMode;
    use crate::core::sheet::{Node, PhemicSheet, Region};
    use crate::core::tincture::Tincture;

    fn argent_sheet() -> PhemicSheet {
        PhemicSheet::assertion()
    }

    // ── Erasure ───────────────────────────────────────────────────────────────

    #[test]
    fn erase_from_even_depth_succeeds() {
        let mut sheet = argent_sheet();
        let node = Node::value("socrates");
        let nid = node.id;
        let rid = sheet.root.id;
        sheet.root.insert_node(node);

        let result = erase(&mut sheet, nid, rid);
        assert!(result.is_applied());
        assert!(sheet.root.nodes.is_empty());
    }

    #[test]
    fn erase_from_odd_depth_is_denied() {
        let mut sheet = argent_sheet();
        let mut child = Region::new(Tincture::Azure, CutMode::Verso);
        let node = Node::value("socrates");
        let nid = node.id;
        child.insert_node(node);
        let cid = sheet.root.insert_child(child);

        let result = erase(&mut sheet, nid, cid);
        assert!(matches!(result, PermissionResult::Denied(DenialReason::NotEvenlyEnclosed { .. })));
    }

    #[test]
    fn erase_also_removes_intra_edges() {
        let mut sheet = argent_sheet();
        let a = Node::value("a");
        let b = Node::value("b");
        let aid = a.id;
        let bid = b.id;
        let edge = Edge::identity(aid, bid);
        let rid = sheet.root.id;
        sheet.root.insert_node(a);
        sheet.root.insert_node(b);
        sheet.root.insert_edge(edge);

        erase(&mut sheet, aid, rid);

        // Edge referencing the erased node should be gone.
        assert!(sheet.root.edges.is_empty());
    }

    // ── Insertion ─────────────────────────────────────────────────────────────

    #[test]
    fn insert_into_odd_depth_succeeds() {
        let mut sheet = argent_sheet();
        let child = Region::new(Tincture::Azure, CutMode::Verso);
        let cid = sheet.root.insert_child(child);

        let node = Node::value("possible-thing");
        let result = insert(&mut sheet, node, cid);
        assert!(result.is_applied());

        let child_region = sheet.find_region(cid).unwrap();
        assert_eq!(child_region.nodes.len(), 1);
    }

    #[test]
    fn insert_into_even_depth_is_denied() {
        let mut sheet = argent_sheet();
        let rid = sheet.root.id;
        let node = Node::value("thing");

        let result = insert(&mut sheet, node, rid);
        assert!(matches!(result, PermissionResult::Denied(DenialReason::NotOddlyEnclosed { .. })));
    }

    // ── Iteration ─────────────────────────────────────────────────────────────

    #[test]
    fn iterate_to_deeper_region_succeeds() {
        let mut sheet = argent_sheet();
        let node = Node::value("man");
        let nid = node.id;
        let root_id = sheet.root.id;
        sheet.root.insert_node(node);

        let mut child = Region::new(Tincture::Argent, CutMode::Recto);
        let grandchild = Region::new(Tincture::Argent, CutMode::Verso);
        let gc_id = grandchild.id;
        child.insert_child(grandchild);
        sheet.root.insert_child(child);

        let result = iterate(&mut sheet, nid, root_id, gc_id);
        assert!(result.is_applied());

        let gc = sheet.find_region(gc_id).unwrap();
        assert_eq!(gc.nodes.len(), 1);
        assert_eq!(gc.nodes[0].label, "man");
        // Copy has a different ID than the original.
        assert_ne!(gc.nodes[0].id, nid);
    }

    #[test]
    fn iterate_to_shallower_region_is_denied() {
        let mut sheet = argent_sheet();
        let child = Region::new(Tincture::Argent, CutMode::Recto);
        let cid = sheet.root.insert_child(child);

        // Place node in child (depth 1) and try to iterate to root (depth 0).
        let node = Node::value("man");
        let nid = node.id;
        sheet.find_region_mut(cid).unwrap().insert_node(node);

        let root_id = sheet.root.id;
        let result = iterate(&mut sheet, nid, cid, root_id);
        assert!(matches!(
            result,
            PermissionResult::Denied(DenialReason::IterationDestNotDeeper { .. })
        ));
    }

    #[test]
    fn iterate_across_tincture_class_without_bridge_is_denied() {
        let mut sheet = argent_sheet();
        let node = Node::value("socrates");
        let nid = node.id;
        let root_id = sheet.root.id;
        sheet.root.insert_node(node);

        // Destination is a Color region — different class from Metal root.
        let child = Region::new(Tincture::Azure, CutMode::Verso);
        let cid = sheet.root.insert_child(child);

        // No reference edge drawn — should be denied.
        let result = iterate(&mut sheet, nid, root_id, cid);
        assert!(matches!(
            result,
            PermissionResult::Denied(DenialReason::TinctureBoundaryRequiresAnnotation)
        ));
    }

    // ── De-iteration ──────────────────────────────────────────────────────────

    #[test]
    fn deiterate_with_copy_at_shallower_depth_succeeds() {
        let mut sheet = argent_sheet();

        // Original at root (depth 0).
        let original = Node::value("man");
        sheet.root.insert_node(original);

        // Copy at depth 2 (even, inside two cuts).
        let mut child = Region::new(Tincture::Argent, CutMode::Recto);
        let mut grandchild = Region::new(Tincture::Argent, CutMode::Verso);
        let copy = Node::value("man"); // same label, same kind
        let copy_id = copy.id;
        let gc_id = grandchild.id;
        grandchild.insert_node(copy);
        child.insert_child(grandchild);
        sheet.root.insert_child(child);

        let result = deiterate(&mut sheet, copy_id, gc_id);
        assert!(result.is_applied());
        assert!(sheet.find_region(gc_id).unwrap().nodes.is_empty());
    }

    #[test]
    fn deiterate_without_copy_is_denied() {
        let mut sheet = argent_sheet();
        let mut child = Region::new(Tincture::Argent, CutMode::Recto);
        let node = Node::value("unique");
        let nid = node.id;
        let cid = child.id;
        child.insert_node(node);
        sheet.root.insert_child(child);

        let result = deiterate(&mut sheet, nid, cid);
        assert!(matches!(
            result,
            PermissionResult::Denied(DenialReason::DeIterationNoCopyAtShallowerDepth)
        ));
    }

    // ── Double-cut ────────────────────────────────────────────────────────────

    #[test]
    fn add_then_remove_double_cut_is_identity() {
        let mut sheet = argent_sheet();
        let node = Node::value("it-rains");
        let nid = node.id;
        let rid = sheet.root.id;
        sheet.root.insert_node(node);

        // Add double cut around the root's content.
        let add_result = add_double_cut(&mut sheet, rid, CutMode::Recto);
        assert!(add_result.is_applied());

        // Root should now have one child (outer cut), which has one child (inner cut),
        // which contains the original node.
        assert!(sheet.root.nodes.is_empty());
        let outer = &sheet.root.children[0];
        let outer_id = outer.id;
        assert_eq!(outer.children.len(), 1);
        assert!(outer.nodes.is_empty());
        let inner = &outer.children[0];
        assert_eq!(inner.nodes[0].id, nid);

        // Remove the double cut.
        let remove_result = remove_double_cut(&mut sheet, outer_id);
        assert!(remove_result.is_applied());

        // Root should be back to its original state.
        assert_eq!(sheet.root.nodes[0].id, nid);
        assert!(sheet.root.children.is_empty());
    }

    #[test]
    fn remove_double_cut_with_mixed_modes_is_denied() {
        let mut sheet = argent_sheet();

        // Add outer=Verso, inner=Recto — mixed modes.
        // We do this manually by first adding Verso then Recto inside it.
        // Easiest: add_double_cut then swap the inner's mode...
        // Actually let's build it directly.
        let mut outer = Region::new(Tincture::Argent, CutMode::Verso);
        let inner = Region::new(Tincture::Argent, CutMode::Recto);
        let outer_id = outer.id;
        outer.children.push(inner);
        sheet.root.insert_child(outer);

        let result = remove_double_cut(&mut sheet, outer_id);
        assert!(matches!(
            result,
            PermissionResult::Denied(DenialReason::DoubleCutModeMismatch { .. })
        ));
    }

    #[test]
    fn remove_double_cut_with_content_between_is_denied() {
        let mut sheet = argent_sheet();

        // Outer cut contains a node AND an inner cut — not empty between.
        let mut outer = Region::new(Tincture::Argent, CutMode::Verso);
        let intruder = Node::value("between");
        outer.insert_node(intruder);
        let inner = Region::new(Tincture::Argent, CutMode::Verso);
        let outer_id = outer.id;
        outer.children.push(inner);
        sheet.root.insert_child(outer);

        let result = remove_double_cut(&mut sheet, outer_id);
        assert!(matches!(result, PermissionResult::Denied(DenialReason::DoubleCutNotEmpty)));
    }
}
