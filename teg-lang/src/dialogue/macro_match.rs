/// Pattern matching and application for TEG-Lang macros (Phase 8).
///
/// ## Pattern matching
///
/// `find_matches` implements backtracking subgraph isomorphism for small,
/// flat patterns (node sets with optional edges, no structural cut nesting).
/// The algorithm is O(n^k) where n = nodes in the region and k = pattern size.
/// For the realistic case of k ≤ 6 this is entirely tractable.
///
/// ## Macro application
///
/// `apply_macro_to_sheet` applies one specific match (binding) of a macro's LHS
/// to a region, then materialises the RHS. It handles:
///   - **Preserved nodes**: variables that appear in both LHS and RHS are kept
///     in place (their NodeId survives the rewrite).
///   - **Removed nodes**: variables or literals present only in the LHS are
///     deleted from the region along with all incident edges.
///   - **Inserted nodes**: variables or literals present only in the RHS are
///     inserted as fresh nodes with new NodeIds.
///   - **Edge cleanup**: cross-region reference edges touching removed nodes
///     are also removed from `PhemicSheet.cross_edges`.
use std::collections::{HashMap, HashSet};

use crate::core::pattern::{MacroBinding, MacroDef, PatternAtom, SubgraphPattern};
use crate::core::sheet::{Edge, Node, NodeId, PhemicSheet, RegionId};

// ── Pattern matching ──────────────────────────────────────────────────────────

/// Find all subgraph matches of `pattern` within the nodes of a single region.
///
/// A match is an injective mapping from each pattern-node index to a distinct
/// actual `NodeId` in the region such that:
///   - Every `Literal` atom matches a node with the exact `kind` and `label`.
///   - Every `Var` atom matches any node.
///   - All pattern edges correspond to actual edges (with the correct direction).
///
/// Returns one `MacroBinding` per distinct match found.
pub fn find_matches(pattern: &SubgraphPattern, sheet: &PhemicSheet, region_id: RegionId) -> Vec<MacroBinding> {
    let region = match sheet.find_region(region_id) {
        Some(r) => r,
        None => return Vec::new(),
    };

    if pattern.nodes.is_empty() {
        // An empty LHS matches unconditionally with an empty binding.
        return vec![HashMap::new()];
    }

    let actual_nodes = &region.nodes;
    let actual_edges = &region.edges;
    let n_actual = actual_nodes.len();

    let mut results = Vec::new();
    let mut binding: MacroBinding = HashMap::with_capacity(pattern.nodes.len());
    let mut used = vec![false; n_actual];

    find_matches_backtrack(
        pattern,
        actual_nodes,
        actual_edges,
        0,
        &mut binding,
        &mut used,
        &mut results,
    );

    results
}

fn find_matches_backtrack(
    pattern: &SubgraphPattern,
    actual_nodes: &[crate::core::sheet::Node],
    actual_edges: &[crate::core::sheet::Edge],
    pat_idx: usize,
    binding: &mut MacroBinding,
    used: &mut Vec<bool>,
    results: &mut Vec<MacroBinding>,
) {
    if pat_idx == pattern.nodes.len() {
        // All pattern-node slots filled. Verify required edges.
        if edges_satisfied(pattern, actual_edges, binding) {
            results.push(binding.clone());
        }
        return;
    }

    let pat_node = &pattern.nodes[pat_idx];

    for (actual_idx, actual) in actual_nodes.iter().enumerate() {
        if used[actual_idx] {
            continue; // injective: each actual node used at most once
        }

        let compatible = match &pat_node.atom {
            PatternAtom::Var(_) => true,
            PatternAtom::Literal { kind, label } => {
                actual.kind == *kind && actual.label == *label
            }
        };

        if compatible {
            binding.insert(pat_idx, actual.id);
            used[actual_idx] = true;
            find_matches_backtrack(
                pattern,
                actual_nodes,
                actual_edges,
                pat_idx + 1,
                binding,
                used,
                results,
            );
            used[actual_idx] = false;
            binding.remove(&pat_idx);
        }
    }
}

/// Check that all pattern edges are present in the actual edge set.
fn edges_satisfied(
    pattern: &SubgraphPattern,
    actual_edges: &[Edge],
    binding: &MacroBinding,
) -> bool {
    pattern.edges.iter().all(|pe| {
        let Some(&src_id) = binding.get(&pe.src_index) else { return false };
        let Some(&tgt_id) = binding.get(&pe.tgt_index) else { return false };
        actual_edges.iter().any(|e| {
            if pe.directed {
                e.src() == src_id && e.tgt() == tgt_id
            } else {
                (e.src() == src_id && e.tgt() == tgt_id)
                    || (e.src() == tgt_id && e.tgt() == src_id)
            }
        })
    })
}

// ── Macro application ─────────────────────────────────────────────────────────

/// The result of applying a macro to a region.
#[derive(Debug)]
pub struct MacroApplyResult {
    /// NodeIds removed from the region.
    pub removed: Vec<NodeId>,
    /// NodeIds inserted into the region.
    pub inserted: Vec<NodeId>,
}

/// Apply a single match of `macro_def.lhs` (given by `binding`) to the specified
/// region, then materialise `macro_def.rhs`.
///
/// ### Preserved vs removed nodes
///
/// A variable `$x` that appears in both `lhs` and `rhs` is **preserved**: the
/// matched node stays in the region unchanged. Only nodes matched by variables
/// (or literals) that do NOT appear in the RHS are removed.
///
/// ### Fresh nodes
///
/// Variables in the RHS that are NOT in the LHS (and literals in the RHS) are
/// inserted as fresh `Node`s with new `NodeId`s.
///
/// ### Edge cleanup
///
/// Intra-region edges touching removed nodes are deleted from the region.
/// Cross-region reference edges touching removed nodes are deleted from
/// `sheet.cross_edges`.
pub fn apply_macro_to_sheet(
    macro_def: &MacroDef,
    sheet: &mut PhemicSheet,
    region_id: RegionId,
    binding: &MacroBinding,
) -> Option<MacroApplyResult> {
    // ── 1. Compute preserved variable names ───────────────────────────────────
    let lhs_var_names: HashSet<String> = macro_def
        .lhs
        .nodes
        .iter()
        .filter_map(|n| n.atom.var_name().map(|s| s.to_owned()))
        .collect();

    let rhs_var_names: HashSet<String> = macro_def
        .rhs
        .nodes
        .iter()
        .filter_map(|n| n.atom.var_name().map(|s| s.to_owned()))
        .collect();

    let preserved_names: HashSet<&str> = lhs_var_names
        .iter()
        .filter(|v| rhs_var_names.contains(v.as_str()))
        .map(|v| v.as_str())
        .collect();

    // Build var-name → NodeId from the LHS binding (for preserved-node lookup).
    let var_name_to_actual: HashMap<&str, NodeId> = macro_def
        .lhs
        .nodes
        .iter()
        .filter_map(|pn| {
            pn.atom
                .var_name()
                .and_then(|v| binding.get(&pn.index).map(|&id| (v, id)))
        })
        .collect();

    // ── 2. Determine which LHS nodes to remove ────────────────────────────────
    let to_remove: Vec<NodeId> = macro_def
        .lhs
        .nodes
        .iter()
        .filter_map(|pn| {
            let is_preserved = pn
                .atom
                .var_name()
                .map(|v| preserved_names.contains(v))
                .unwrap_or(false);
            if is_preserved {
                None
            } else {
                binding.get(&pn.index).copied()
            }
        })
        .collect();

    // ── 3. Remove pure-LHS nodes and their incident edges from the region ─────
    let region = sheet.root.find_mut(region_id)?;
    for &nid in &to_remove {
        region.remove_node_direct(nid);
    }
    region.edges.retain(|e| {
        !to_remove.contains(&e.src()) && !to_remove.contains(&e.tgt())
    });

    // Clean up cross-region reference edges on the sheet level.
    sheet.cross_edges.retain(|e| {
        !to_remove.contains(&e.src) && !to_remove.contains(&e.tgt)
    });

    // ── 4. Materialise RHS nodes ──────────────────────────────────────────────
    let mut inserted: Vec<NodeId> = Vec::new();
    // Maps RHS pattern-node index → actual NodeId (existing or freshly created).
    let mut rhs_id_map: HashMap<usize, NodeId> = HashMap::new();

    let region = sheet.root.find_mut(region_id)?;
    for rhs_node in &macro_def.rhs.nodes {
        match &rhs_node.atom {
            PatternAtom::Var(v) if preserved_names.contains(v.as_str()) => {
                // Preserved: the node already lives in the region; just record its ID.
                if let Some(&existing_id) = var_name_to_actual.get(v.as_str()) {
                    rhs_id_map.insert(rhs_node.index, existing_id);
                }
            }
            PatternAtom::Var(v) => {
                // Fresh node (variable not in LHS or not preserved).
                let node = Node::value(v.clone());
                let nid = node.id;
                inserted.push(nid);
                rhs_id_map.insert(rhs_node.index, nid);
                region.insert_node(node);
            }
            PatternAtom::Literal { kind, label } => {
                let node = Node::new(*kind, label.clone());
                let nid = node.id;
                inserted.push(nid);
                rhs_id_map.insert(rhs_node.index, nid);
                region.insert_node(node);
            }
        }
    }

    // ── 5. Insert RHS edges ───────────────────────────────────────────────────
    for rhs_edge in &macro_def.rhs.edges {
        if let (Some(&src_id), Some(&tgt_id)) = (
            rhs_id_map.get(&rhs_edge.src_index),
            rhs_id_map.get(&rhs_edge.tgt_index),
        ) {
            let edge = if rhs_edge.directed {
                Edge::dependency(src_id, tgt_id)
            } else {
                Edge::identity(src_id, tgt_id)
            };
            sheet.root.find_mut(region_id)?.insert_edge(edge);
        }
    }

    Some(MacroApplyResult { removed: to_remove, inserted })
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::cut::CutMode;
    use crate::core::pattern::{MacroDef, PatternEdge, PatternNode, SubgraphPattern};
    use crate::core::sheet::{Node, PhemicSheet, Region};
    use crate::core::tincture::Tincture;

    fn sheet_with_nodes(labels: &[&str]) -> (PhemicSheet, RegionId) {
        let mut sheet = PhemicSheet::assertion();
        let rid = sheet.root.id;
        for &label in labels {
            sheet.root.insert_node(Node::value(label));
        }
        (sheet, rid)
    }

    // ── find_matches ──────────────────────────────────────────────────────────

    #[test]
    fn empty_pattern_matches_any_region() {
        let (sheet, rid) = sheet_with_nodes(&["x"]);
        let pat = SubgraphPattern::empty();
        let matches = find_matches(&pat, &sheet, rid);
        assert_eq!(matches.len(), 1);
        assert!(matches[0].is_empty());
    }

    #[test]
    fn single_var_matches_all_nodes() {
        let (sheet, rid) = sheet_with_nodes(&["a", "b", "c"]);
        let pat = SubgraphPattern::single_var("x");
        let matches = find_matches(&pat, &sheet, rid);
        assert_eq!(matches.len(), 3); // one match per node
    }

    #[test]
    fn literal_matches_only_exact_label() {
        let (sheet, rid) = sheet_with_nodes(&["alpha", "beta", "alpha"]);
        let pat = SubgraphPattern::single_literal("alpha");
        let matches = find_matches(&pat, &sheet, rid);
        // "alpha" appears twice → two matches
        assert_eq!(matches.len(), 2);
    }

    #[test]
    fn literal_no_match_returns_empty() {
        let (sheet, rid) = sheet_with_nodes(&["x", "y"]);
        let pat = SubgraphPattern::single_literal("z");
        let matches = find_matches(&pat, &sheet, rid);
        assert!(matches.is_empty());
    }

    #[test]
    fn two_var_pattern_binds_distinct_nodes() {
        let (sheet, rid) = sheet_with_nodes(&["a", "b"]);
        let pat = SubgraphPattern {
            nodes: vec![
                PatternNode { index: 0, atom: PatternAtom::Var("x".into()) },
                PatternNode { index: 1, atom: PatternAtom::Var("y".into()) },
            ],
            edges: Vec::new(),
        };
        let matches = find_matches(&pat, &sheet, rid);
        // 2 nodes, 2 slots → 2 ordered assignments (a→x b→y and b→x a→y)
        assert_eq!(matches.len(), 2);
        // Each binding must map both indices to different NodeIds.
        for b in &matches {
            assert_ne!(b[&0], b[&1]);
        }
    }

    #[test]
    fn edge_requirement_filters_matches() {
        let mut sheet = PhemicSheet::assertion();
        let rid = sheet.root.id;
        let a = Node::value("a");
        let b = Node::value("b");
        let c = Node::value("c");
        let aid = a.id;
        let bid = b.id;
        sheet.root.insert_node(a);
        sheet.root.insert_node(b);
        sheet.root.insert_node(c);
        // Only a -- b edge exists; c is isolated.
        sheet.root.insert_edge(Edge::identity(aid, bid));

        let pat = SubgraphPattern {
            nodes: vec![
                PatternNode { index: 0, atom: PatternAtom::Var("x".into()) },
                PatternNode { index: 1, atom: PatternAtom::Var("y".into()) },
            ],
            edges: vec![PatternEdge { src_index: 0, tgt_index: 1, directed: false }],
        };
        let matches = find_matches(&pat, &sheet, rid);
        // Only a--b and b--a satisfy the undirected edge requirement.
        assert_eq!(matches.len(), 2);
    }

    // ── apply_macro_to_sheet ──────────────────────────────────────────────────

    #[test]
    fn apply_literal_rename_macro() {
        let mut sheet = PhemicSheet::assertion();
        let rid = sheet.root.id;
        sheet.root.insert_node(Node::value("old"));

        // macro rename : ermine { old => new }
        let lhs = SubgraphPattern::single_literal("old");
        let rhs = SubgraphPattern::single_literal("new");
        let m = MacroDef::new("rename", Tincture::Ermine, lhs.clone(), rhs);

        let matches = find_matches(&lhs, &sheet, rid);
        assert_eq!(matches.len(), 1);
        let binding = matches.into_iter().next().unwrap();

        let result = apply_macro_to_sheet(&m, &mut sheet, rid, &binding).unwrap();
        assert_eq!(result.removed.len(), 1);
        assert_eq!(result.inserted.len(), 1);

        // Region now contains "new", not "old".
        let region = sheet.find_region(rid).unwrap();
        assert_eq!(region.nodes.len(), 1);
        assert_eq!(region.nodes[0].label, "new");
    }

    #[test]
    fn apply_var_macro_preserves_shared_variable() {
        let mut sheet = PhemicSheet::assertion();
        let rid = sheet.root.id;
        let n = Node::value("thing");
        let orig_id = n.id;
        sheet.root.insert_node(n);

        // macro annotate : azure { $x => $x }  (identity: no change)
        let lhs = SubgraphPattern::single_var("x");
        let rhs = SubgraphPattern::single_var("x");
        let m = MacroDef::new("identity", Tincture::Azure, lhs.clone(), rhs);

        let matches = find_matches(&lhs, &sheet, rid);
        assert_eq!(matches.len(), 1);
        let binding = matches.into_iter().next().unwrap();

        let result = apply_macro_to_sheet(&m, &mut sheet, rid, &binding).unwrap();
        // Preserved variable → nothing removed, nothing inserted.
        assert!(result.removed.is_empty());
        assert!(result.inserted.is_empty());

        // Original node still present with same ID.
        let region = sheet.find_region(rid).unwrap();
        assert_eq!(region.nodes.len(), 1);
        assert_eq!(region.nodes[0].id, orig_id);
    }

    #[test]
    fn apply_macro_removes_cross_edges_for_deleted_nodes() {
        let mut sheet = PhemicSheet::assertion();
        let rid = sheet.root.id;
        let actual = Node::value("doomed");
        let actual_id = actual.id;
        sheet.root.insert_node(actual);

        let mut child = Region::new(Tincture::Azure, CutMode::Verso);
        let poss = Node::value("poss");
        child.insert_node(poss);
        sheet.root.insert_child(child);

        // Add a cross-region edge from "doomed" to "poss".
        sheet.add_reference(actual_id, Tincture::Argent, {
            let r = sheet.root.children[0].nodes[0].id;
            r
        }, Tincture::Azure).unwrap();
        assert_eq!(sheet.cross_edges.len(), 1);

        // macro erase_actual : ermine { doomed => }
        let lhs = SubgraphPattern::single_literal("doomed");
        let rhs = SubgraphPattern::empty();
        let m = MacroDef::new("erase_actual", Tincture::Ermine, lhs.clone(), rhs);

        let matches = find_matches(&lhs, &sheet, rid);
        let binding = matches.into_iter().next().unwrap();
        apply_macro_to_sheet(&m, &mut sheet, rid, &binding).unwrap();

        // Cross-edge should be cleaned up.
        assert!(sheet.cross_edges.is_empty());
    }
}
