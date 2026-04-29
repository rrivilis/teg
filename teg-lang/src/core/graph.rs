/// Graph traversal utilities for the Phemic sheet.
///
/// These are the primitives the propagation engine uses to:
/// - Enumerate regions by stratum (tincture class) for stratified evaluation
/// - Determine enclosure parity for permission checking
/// - Find which cross-region edges are affected by a region modification
/// - Walk the region tree for subgraph matching
use crate::core::sheet::{NodeId, PhemicSheet, RefEdgeId, Region, RegionId};
use crate::core::tincture::TinctureClass;

// ── Parity ────────────────────────────────────────────────────────────────────

/// The enclosure parity of a region: inside an even or odd number of cuts.
///
/// - `Even`: the region is at depth 0, 2, 4, … — a "positive" area.
///   Graphs here are asserted. Permission 1 (Erasure) applies.
/// - `Odd`: the region is at depth 1, 3, 5, … — a "negative" area.
///   Graphs here are denied. Permission 2 (Insertion) applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Parity {
    Even,
    Odd,
}

impl Parity {
    pub fn of(depth: usize) -> Self {
        if depth.is_multiple_of(2) { Parity::Even } else { Parity::Odd }
    }

    pub fn is_even(self) -> bool { self == Parity::Even }
    pub fn is_odd(self)  -> bool { self == Parity::Odd }
}

// ── Stratified region enumeration ─────────────────────────────────────────────

/// All regions in the sheet, stratified by tincture class.
///
/// Returns three buckets in evaluation order: Metal regions, then Color, then Fur.
/// Within each bucket, regions are in depth-first order (shallow first).
///
/// Used by the propagation engine to evaluate consequences in the correct order:
/// actual facts propagate before possibilities, which propagate before necessities.
pub fn regions_by_stratum(sheet: &PhemicSheet) -> [Vec<(&Region, usize)>; 3] {
    let mut metals = Vec::new();
    let mut colors = Vec::new();
    let mut furs   = Vec::new();

    for (region, depth) in sheet.root.all_regions_with_depth() {
        match region.tincture.class() {
            TinctureClass::Metal => metals.push((region, depth)),
            TinctureClass::Color => colors.push((region, depth)),
            TinctureClass::Fur   => furs.push((region, depth)),
        }
    }

    [metals, colors, furs]
}

/// All regions in the sheet with their enclosure parity, in depth-first order.
pub fn regions_with_parity(sheet: &PhemicSheet) -> Vec<(&Region, Parity)> {
    sheet
        .root
        .all_regions_with_depth()
        .into_iter()
        .map(|(r, d)| (r, Parity::of(d)))
        .collect()
}

// ── Affected region queries ───────────────────────────────────────────────────

/// The IDs of all cross-region reference edges that touch a given region.
///
/// "Touch" means: either the source or target node lives in that region.
/// Used by the propagation engine to enqueue rules for re-evaluation after
/// a region is modified.
pub fn ref_edges_touching_region(
    sheet: &PhemicSheet,
    region_id: RegionId,
) -> Vec<RefEdgeId> {
    sheet
        .cross_edges
        .iter()
        .filter(|e| {
            sheet.region_of_node(e.src).map(|r| r.id) == Some(region_id)
                || sheet.region_of_node(e.tgt).map(|r| r.id) == Some(region_id)
        })
        .map(|e| e.id)
        .collect()
}

/// All region IDs reachable from the given region (its subtree, self-inclusive).
///
/// Used to determine the full scope of a subgraph match: if a permission fires
/// on region R, all of R's descendants may also be affected.
pub fn subtree_region_ids(root: &Region) -> Vec<RegionId> {
    root.all_regions().iter().map(|r| r.id).collect()
}

// ── Node membership ───────────────────────────────────────────────────────────

/// Returns the tincture class of the node's containing region, if found.
///
/// This is the key operation for the propagation engine: it answers "what
/// ontological domain does this node live in right now?"
pub fn node_class(sheet: &PhemicSheet, node_id: NodeId) -> Option<TinctureClass> {
    sheet
        .region_of_node(node_id)
        .map(|r| r.tincture.class())
}

// ── Path queries ──────────────────────────────────────────────────────────────

/// The sequence of region IDs from the root to the given target region (inclusive).
/// Returns None if the target is not in the tree.
///
/// Used for parity computation and for determining the cut-mode sequence
/// along a path (needed for the mixed double-cut analysis).
pub fn path_to_region(root: &Region, target: RegionId) -> Option<Vec<RegionId>> {
    fn walk(current: &Region, target: RegionId, path: &mut Vec<RegionId>) -> bool {
        path.push(current.id);
        if current.id == target {
            return true;
        }
        for child in &current.children {
            if walk(child, target, path) {
                return true;
            }
        }
        path.pop();
        false
    }

    let mut path = Vec::new();
    if walk(root, target, &mut path) {
        Some(path)
    } else {
        None
    }
}

/// The sequence of cut modes along the path from root to target.
///
/// The root has no cut (it is None). Each step into a child region adds
/// that child's CutMode. The result is the "modal history" of the region —
/// the sequence of verso/recto flips that determines how negation has
/// accumulated at this depth.
///
/// Example: [Verso, Recto] means the target is inside a verso cut that is
/// itself inside a recto cut from the outside. The effective modal reading
/// is recto_cut { verso_cut { G } } ≡ □_t(¬G).
pub fn cut_sequence_to_region(
    root: &Region,
    target: RegionId,
) -> Option<Vec<crate::core::cut::CutMode>> {
    let path_ids = path_to_region(root, target)?;
    // Collect cut modes by looking up each region in the path after the root.
    // The root itself has no cut; each subsequent step has Some(mode).
    let modes = path_ids
        .iter()
        .skip(1) // skip the root, which has no cut
        .filter_map(|&id| root.find(id).and_then(|r| r.cut))
        .collect();
    Some(modes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::cut::CutMode;
    use crate::core::sheet::{Node, PhemicSheet, Region};
    use crate::core::tincture::Tincture;

    fn make_sheet() -> PhemicSheet {
        PhemicSheet::assertion()
    }

    #[test]
    fn root_parity_is_even() {
        let sheet = make_sheet();
        let pairs = regions_with_parity(&sheet);
        assert_eq!(pairs.len(), 1);
        assert_eq!(pairs[0].1, Parity::Even);
    }

    #[test]
    fn child_parity_is_odd() {
        let mut sheet = make_sheet();
        let child = Region::new(Tincture::Azure, CutMode::Verso);
        sheet.root.insert_child(child);

        let pairs = regions_with_parity(&sheet);
        assert_eq!(pairs.len(), 2);
        let child_pair = pairs.iter().find(|(r, _)| r.tincture == Tincture::Azure).unwrap();
        assert_eq!(child_pair.1, Parity::Odd);
    }

    #[test]
    fn stratification_puts_metal_first() {
        let mut sheet = make_sheet(); // root is Argent (Metal)
        let color_child = Region::new(Tincture::Azure, CutMode::Verso);
        sheet.root.insert_child(color_child);

        let strata = regions_by_stratum(&sheet);
        assert!(!strata[0].is_empty(), "Metal stratum should be non-empty");
        assert!(!strata[1].is_empty(), "Color stratum should be non-empty");
        assert!(strata[2].is_empty(),  "Fur stratum should be empty here");

        assert_eq!(strata[0][0].0.tincture, Tincture::Argent);
        assert_eq!(strata[1][0].0.tincture, Tincture::Azure);
    }

    #[test]
    fn path_to_root_is_just_root() {
        let sheet = make_sheet();
        let path = path_to_region(&sheet.root, sheet.root.id).unwrap();
        assert_eq!(path, vec![sheet.root.id]);
    }

    #[test]
    fn path_to_child_region() {
        let mut sheet = make_sheet();
        let child = Region::new(Tincture::Azure, CutMode::Verso);
        let child_id = sheet.root.insert_child(child);

        let path = path_to_region(&sheet.root, child_id).unwrap();
        assert_eq!(path, vec![sheet.root.id, child_id]);
    }

    #[test]
    fn cut_sequence_for_double_nested_region() {
        let mut sheet = make_sheet();
        let mut mid = Region::new(Tincture::Azure, CutMode::Verso);
        let inner = Region::new(Tincture::Argent, CutMode::Recto);
        let inner_id = mid.insert_child(inner);
        sheet.root.insert_child(mid);

        let seq = cut_sequence_to_region(&sheet.root, inner_id).unwrap();
        assert_eq!(seq, vec![CutMode::Verso, CutMode::Recto]);
    }

    #[test]
    fn node_class_returns_correct_tincture_class() {
        let mut sheet = make_sheet();
        let node = Node::value("socrates");
        let nid = node.id;
        sheet.root.insert_node(node);

        assert_eq!(node_class(&sheet, nid), Some(TinctureClass::Metal));
    }

    #[test]
    fn ref_edge_touching_returns_correct_ids() {
        let mut sheet = make_sheet();
        let actual = Node::value("socrates");
        let possible = Node::predicate("wise");
        let a_id = actual.id;
        let p_id = possible.id;
        sheet.root.insert_node(actual);

        let mut child = Region::new(Tincture::Azure, CutMode::Verso);
        let child_id = child.id;
        child.insert_node(possible);
        sheet.root.insert_child(child);

        let ref_id = sheet
            .add_reference(a_id, Tincture::Argent, p_id, Tincture::Azure)
            .unwrap();

        let touching = ref_edges_touching_region(&sheet, child_id);
        assert_eq!(touching, vec![ref_id]);
    }
}
