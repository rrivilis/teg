/// LayoutStore: maps NodeIds to screen positions and RegionIds to bounding rects.
///
/// Position is not part of the computational core (nodes have no coordinates in
/// the semantic model). Layout is a rendering concern. The Graphist's "placement"
/// of a node determines which region it inhabits — that is the semantically
/// significant act. The exact pixel position within that region is for display.
///
/// `auto_layout` produces a readable hierarchical layout from any PhemicSheet
/// without interactive input. Phase 5 (interactive editor) will let the Graphist
/// place nodes and drag cut regions manually; this store is the substrate for both.
use std::collections::HashMap;

use egui::{Pos2, Rect, Vec2, pos2};

use crate::core::sheet::{NodeId, PhemicSheet, Region, RegionId};

// Layout constants
const CANVAS_MARGIN: f32    = 20.0;  // inset from canvas edge to root region
const REGION_INSET: f32     = 28.0;  // space from a region's bounds to its content
const SIBLING_GAP: f32      = 6.0;   // gap between sibling child regions
const NODE_ROW_HEIGHT: f32  = 56.0;  // vertical space reserved for a row of nodes

pub struct LayoutStore {
    node_positions: HashMap<NodeId, Pos2>,
    region_bounds:  HashMap<RegionId, Rect>,
}

impl LayoutStore {
    pub fn new() -> Self {
        Self {
            node_positions: HashMap::new(),
            region_bounds:  HashMap::new(),
        }
    }

    pub fn set_node_pos(&mut self, id: NodeId, pos: Pos2) {
        self.node_positions.insert(id, pos);
    }

    pub fn node_pos(&self, id: NodeId) -> Option<Pos2> {
        self.node_positions.get(&id).copied()
    }

    pub fn set_region_bounds(&mut self, id: RegionId, rect: Rect) {
        self.region_bounds.insert(id, rect);
    }

    pub fn region_bounds(&self, id: RegionId) -> Option<Rect> {
        self.region_bounds.get(&id).copied()
    }

    /// Automatically assign positions and bounds for every node and region
    /// in the sheet, given the canvas rectangle.
    ///
    /// The layout is hierarchical:
    /// - The root region fills the canvas minus margins.
    /// - A region with nodes and children splits vertically: nodes in the upper
    ///   strip, children occupying the lower portion side-by-side.
    /// - Nodes within a strip are distributed evenly along its horizontal axis.
    /// - Recursion produces nested, readable graph structure.
    pub fn auto_layout(sheet: &PhemicSheet, canvas: Rect) -> Self {
        let mut store = Self::new();
        let root_bounds = canvas.shrink(CANVAS_MARGIN);
        layout_region(&sheet.root, root_bounds, &mut store);
        store
    }
}

impl Default for LayoutStore {
    fn default() -> Self {
        Self::new()
    }
}

// ── Recursive layout ──────────────────────────────────────────────────────────

fn layout_region(region: &Region, bounds: Rect, store: &mut LayoutStore) {
    store.set_region_bounds(region.id, bounds);

    let inner = bounds.shrink(REGION_INSET);
    // Guard against degenerate sizes.
    if inner.width() < 10.0 || inner.height() < 10.0 {
        return;
    }

    let n_nodes    = region.nodes.len();
    let n_children = region.children.len();

    match (n_nodes, n_children) {
        (0, 0) => {}

        (_, 0) => {
            // Nodes only — distribute horizontally in the center of the region.
            place_nodes_in_strip(&region.nodes, inner, store);
        }

        (0, _) => {
            // Children only — distribute children across the full inner area.
            distribute_children(&region.children, inner, store);
        }

        (_, _) => {
            // Both nodes and children — nodes get a horizontal strip at the top;
            // children share the remaining area below.
            let node_height = NODE_ROW_HEIGHT.min(inner.height() * 0.35);
            let node_strip = Rect::from_min_size(
                inner.min,
                Vec2::new(inner.width(), node_height),
            );
            let child_area = Rect::from_min_max(
                pos2(inner.min.x, inner.min.y + node_height + 6.0),
                inner.max,
            );

            place_nodes_in_strip(&region.nodes, node_strip, store);
            distribute_children(&region.children, child_area, store);
        }
    }
}

/// Place nodes evenly along the horizontal center-line of `strip`.
fn place_nodes_in_strip(nodes: &[crate::core::sheet::Node], strip: Rect, store: &mut LayoutStore) {
    let n = nodes.len();
    if n == 0 {
        return;
    }
    let step = strip.width() / (n as f32 + 1.0);
    let y = strip.center().y;
    for (i, node) in nodes.iter().enumerate() {
        let x = strip.min.x + step * (i as f32 + 1.0);
        store.set_node_pos(node.id, pos2(x, y));
    }
}

/// Distribute child regions evenly along the horizontal axis of `area`.
fn distribute_children(children: &[Region], area: Rect, store: &mut LayoutStore) {
    let n = children.len();
    if n == 0 {
        return;
    }
    let total_gap  = SIBLING_GAP * (n as f32 - 1.0);
    let child_width = (area.width() - total_gap) / n as f32;

    for (i, child) in children.iter().enumerate() {
        let x_min = area.min.x + i as f32 * (child_width + SIBLING_GAP);
        let child_bounds = Rect::from_min_max(
            pos2(x_min, area.min.y),
            pos2(x_min + child_width, area.max.y),
        );
        layout_region(child, child_bounds, store);
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::cut::CutMode;
    use crate::core::sheet::{Node, PhemicSheet, Region};
    use crate::core::tincture::Tincture;
    use egui::Rect;

    fn canvas() -> Rect {
        Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0))
    }

    #[test]
    fn root_region_gets_canvas_bounds() {
        let sheet = PhemicSheet::assertion();
        let layout = LayoutStore::auto_layout(&sheet, canvas());
        let bounds = layout.region_bounds(sheet.root.id).unwrap();
        // Root bounds should be canvas minus CANVAS_MARGIN on each side.
        assert!((bounds.width() - (800.0 - 2.0 * CANVAS_MARGIN)).abs() < 1.0);
        assert!((bounds.height() - (600.0 - 2.0 * CANVAS_MARGIN)).abs() < 1.0);
    }

    #[test]
    fn single_node_gets_position() {
        let mut sheet = PhemicSheet::assertion();
        let node = Node::value("socrates");
        let nid = node.id;
        sheet.root.insert_node(node);

        let layout = LayoutStore::auto_layout(&sheet, canvas());
        assert!(layout.node_pos(nid).is_some());
    }

    #[test]
    fn multiple_nodes_get_distinct_positions() {
        let mut sheet = PhemicSheet::assertion();
        let a = Node::value("man");
        let b = Node::value("mortal");
        let aid = a.id;
        let bid = b.id;
        sheet.root.insert_node(a);
        sheet.root.insert_node(b);

        let layout = LayoutStore::auto_layout(&sheet, canvas());
        let pa = layout.node_pos(aid).unwrap();
        let pb = layout.node_pos(bid).unwrap();
        assert!((pa.x - pb.x).abs() > 1.0, "nodes should have different x positions");
    }

    #[test]
    fn child_region_gets_bounds_within_parent() {
        let mut sheet = PhemicSheet::assertion();
        let child = Region::new(Tincture::Azure, CutMode::Verso);
        let cid = sheet.root.insert_child(child);

        let layout = LayoutStore::auto_layout(&sheet, canvas());
        let parent_b = layout.region_bounds(sheet.root.id).unwrap();
        let child_b = layout.region_bounds(cid).unwrap();

        assert!(child_b.min.x >= parent_b.min.x);
        assert!(child_b.min.y >= parent_b.min.y);
        assert!(child_b.max.x <= parent_b.max.x);
        assert!(child_b.max.y <= parent_b.max.y);
    }

    #[test]
    fn two_sibling_children_are_side_by_side() {
        let mut sheet = PhemicSheet::assertion();
        let left  = Region::new(Tincture::Azure, CutMode::Verso);
        let right = Region::new(Tincture::Gules, CutMode::Recto);
        let lid = left.id;
        let rid = right.id;
        sheet.root.insert_child(left);
        sheet.root.insert_child(right);

        let layout = LayoutStore::auto_layout(&sheet, canvas());
        let lb = layout.region_bounds(lid).unwrap();
        let rb = layout.region_bounds(rid).unwrap();

        // Right child should be to the right of the left child.
        assert!(rb.min.x > lb.max.x - 1.0, "right child should be to the right");
        // Both should be at the same vertical position.
        assert!((lb.min.y - rb.min.y).abs() < 1.0);
    }

    #[test]
    fn nodes_in_upper_strip_when_children_present() {
        let mut sheet = PhemicSheet::assertion();
        let node = Node::value("man");
        let nid = node.id;
        sheet.root.insert_node(node);

        let child = Region::new(Tincture::Azure, CutMode::Verso);
        let cid = sheet.root.insert_child(child);

        let layout = LayoutStore::auto_layout(&sheet, canvas());
        let node_pos  = layout.node_pos(nid).unwrap();
        let child_b   = layout.region_bounds(cid).unwrap();

        // Node should be above the child region's top edge.
        assert!(node_pos.y < child_b.min.y, "node should be above child region");
    }
}
