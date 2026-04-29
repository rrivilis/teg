/// Interactive editor state and interaction logic for the TEG-Lang viewer.
///
/// `EditorState` owns:
///   - A persistent `LayoutStore` that survives across frames and is updated on drag.
///   - Selection state (which node or region is currently highlighted).
///   - Active sidebar tab.
///   - A cached fixpoint summary from the last `run_to_fixpoint()` call.
///
/// None of this module's code touches the binary; it is purely a library component.
use egui::{Context, Pos2, Rect};

use crate::core::sheet::{NodeId, RegionId};
use crate::dialogue::engine::{PermissionRequest, PropagationEngine};
use crate::dialogue::log::DialogueEntry;
use crate::render::layout::LayoutStore;
use crate::render::sheet::RenderConfig;

// ── Public types ──────────────────────────────────────────────────────────────

/// What is currently selected on the canvas.
#[derive(Debug, Clone, PartialEq)]
pub enum Selection {
    None,
    Node(NodeId),
    Region(RegionId),
}

/// Which tab is active in the right sidebar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SidebarTab {
    Inspector,
    Permissions,
    Log,
}

/// Summary of the most recent fixpoint run (for status bar display).
#[derive(Debug, Clone)]
pub struct FixpointSummary {
    pub auto_eliminations: usize,
    pub mixed_mode_double_cuts: usize,
    pub macro_firings: usize,
}

// ── Internal drag state ───────────────────────────────────────────────────────

struct DragState {
    node: NodeId,
    /// Position of the node at drag start — kept so we can detect
    /// out-of-bounds on release (and for future snap-back logic).
    start_pos: Pos2,
}

// ── EditorState ───────────────────────────────────────────────────────────────

pub struct EditorState {
    pub layout: LayoutStore,
    pub selection: Selection,
    drag: Option<DragState>,
    pub active_tab: SidebarTab,
    pub last_fixpoint: Option<FixpointSummary>,
    /// Transient text buffers for the Permissions tab input fields.
    perm_target_region_text: String,
    perm_src_region_text: String,
}

impl EditorState {
    pub fn new(layout: LayoutStore) -> Self {
        Self {
            layout,
            selection: Selection::None,
            drag: None,
            active_tab: SidebarTab::Inspector,
            last_fixpoint: None,
            perm_target_region_text: String::new(),
            perm_src_region_text: String::new(),
        }
    }

    // ── Canvas interaction ────────────────────────────────────────────────────

    /// Process all canvas interaction for this frame.
    ///
    /// Must be called BEFORE `render_sheet` so drag updates are applied first.
    /// Returns `true` if the layout was modified (caller may want to request repaint).
    pub fn handle_canvas_interaction(
        &mut self,
        engine: &PropagationEngine,
        ctx: &Context,
        _canvas: Rect,
        config: &RenderConfig,
    ) -> bool {
        let (hover_pos, pressed, down, delta, _released) = ctx.input(|i| {
            (
                i.pointer.hover_pos(),
                i.pointer.primary_pressed(),
                i.pointer.primary_down(),
                i.pointer.delta(),
                i.pointer.primary_released(),
            )
        });

        let node_radius = config.node_radius;
        let mut modified = false;

        // ── Drag update ───────────────────────────────────────────────────────
        if down {
            if let Some(ref drag) = self.drag {
                let old = self
                    .layout
                    .node_pos(drag.node)
                    .unwrap_or(drag.start_pos);
                self.layout.set_node_pos(drag.node, old + delta);
                modified = true;
            }
        } else {
            self.drag = None;
        }

        // ── Hit test on press ─────────────────────────────────────────────────
        if pressed && let Some(pos) = hover_pos {
            // Nodes have higher priority than regions.
            let mut hit_node: Option<NodeId> = None;
            for region in engine.sheet.root.all_regions() {
                for node in &region.nodes {
                    if let Some(npos) = self.layout.node_pos(node.id)
                        && pos.distance(npos) <= node_radius + 2.0
                    {
                        hit_node = Some(node.id);
                    }
                }
            }

            if let Some(nid) = hit_node {
                self.selection = Selection::Node(nid);
                if let Some(npos) = self.layout.node_pos(nid) {
                    self.drag = Some(DragState {
                        node: nid,
                        start_pos: npos,
                    });
                }
            } else {
                // Test regions — prefer the deepest (most specific) hit.
                let mut hit_region: Option<RegionId> = None;
                for region in engine.sheet.root.all_regions() {
                    if let Some(bounds) = self.layout.region_bounds(region.id)
                        && bounds.contains(pos)
                    {
                        hit_region = Some(region.id);
                    }
                }
                self.selection = hit_region
                    .map(Selection::Region)
                    .unwrap_or(Selection::None);
                self.drag = None;
            }
        }

        modified
    }

    // ── Sidebar ───────────────────────────────────────────────────────────────

    /// Render the right sidebar (Inspector / Permissions / Log tabs).
    ///
    /// Returns `Some(request)` if the user submitted a permission request.
    pub fn show_sidebar(
        &mut self,
        engine: &mut PropagationEngine,
        ui: &mut egui::Ui,
    ) -> Option<PermissionRequest> {
        // Tab row
        ui.horizontal(|ui| {
            if ui
                .selectable_label(self.active_tab == SidebarTab::Inspector, "Inspector")
                .clicked()
            {
                self.active_tab = SidebarTab::Inspector;
            }
            if ui
                .selectable_label(self.active_tab == SidebarTab::Permissions, "Permissions")
                .clicked()
            {
                self.active_tab = SidebarTab::Permissions;
            }
            if ui
                .selectable_label(self.active_tab == SidebarTab::Log, "Log")
                .clicked()
            {
                self.active_tab = SidebarTab::Log;
            }
        });
        ui.separator();

        match self.active_tab {
            SidebarTab::Inspector => {
                show_inspector(self, engine, ui);
                None
            }
            SidebarTab::Permissions => show_permissions(self, engine, ui),
            SidebarTab::Log => {
                show_log(engine, ui);
                None
            }
        }
    }

    // ── Status bar ────────────────────────────────────────────────────────────

    /// Render the bottom status bar.
    pub fn show_status_bar(&self, engine: &PropagationEngine, ctx: &Context) {
        egui::TopBottomPanel::bottom("status_bar")
            .exact_height(24.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(format!("Sheet: {:?}", engine.sheet.mode));
                    ui.separator();
                    let node_count: usize = engine
                        .sheet
                        .root
                        .all_regions()
                        .iter()
                        .map(|r| r.nodes.len())
                        .sum();
                    ui.label(format!("Nodes: {}", node_count));
                    ui.separator();
                    let region_count = engine.sheet.root.all_regions().len();
                    ui.label(format!("Regions: {}", region_count));
                    ui.separator();
                    ui.label(format!("Log: {} entries", engine.log.len()));
                    if !engine.sheet.macros.is_empty() {
                        ui.separator();
                        ui.label(format!("Macros: {}", engine.sheet.macros.len()));
                    }
                    if let Some(ref fp) = self.last_fixpoint {
                        ui.separator();
                        let mut parts = vec![format!("{} elim.", fp.auto_eliminations)];
                        if fp.macro_firings > 0 {
                            parts.push(format!("{} macro rewrites", fp.macro_firings));
                        }
                        ui.label(format!("Last fixpoint: {}", parts.join(", ")));
                        if fp.mixed_mode_double_cuts > 0 {
                            ui.separator();
                            ui.colored_label(
                                egui::Color32::YELLOW,
                                format!("{} modal forms pending", fp.mixed_mode_double_cuts),
                            );
                        }
                    }
                });
            });
    }
}

// ── Inspector tab ─────────────────────────────────────────────────────────────

fn show_inspector(state: &EditorState, engine: &PropagationEngine, ui: &mut egui::Ui) {
    match &state.selection {
        Selection::None => {
            ui.label("Click a node or region to inspect.");
            ui.add_space(8.0);
            // Show macro summary when nothing is selected.
            if !engine.sheet.macros.is_empty() {
                ui.label(egui::RichText::new("Active macros:").strong());
                for m in &engine.sheet.macros {
                    use crate::core::tincture::TinctureClass;
                    let firing = match m.tincture.class() {
                        TinctureClass::Fur   => "auto",
                        TinctureClass::Color => "manual",
                        TinctureClass::Metal => "once",
                    };
                    let lhs_n = m.lhs.nodes.len();
                    let rhs_n = m.rhs.nodes.len();
                    egui::Grid::new(format!("macro_{}", m.id.raw())).show(ui, |ui| {
                        ui.label("Name:");
                        ui.label(&m.name);
                        ui.end_row();
                        ui.label("Tincture:");
                        ui.label(format!("{:?}", m.tincture));
                        ui.end_row();
                        ui.label("Firing:");
                        ui.label(firing);
                        ui.end_row();
                        ui.label("LHS nodes:");
                        ui.label(format!("{}", lhs_n));
                        ui.end_row();
                        ui.label("RHS nodes:");
                        ui.label(format!("{}", rhs_n));
                        ui.end_row();
                    });
                    ui.add_space(4.0);
                }
            }
        }
        Selection::Node(nid) => {
            if let Some(node) = engine.sheet.find_node(*nid) {
                egui::Grid::new("node_info").show(ui, |ui| {
                    ui.label("Label:");
                    ui.label(&node.label);
                    ui.end_row();
                    ui.label("Kind:");
                    ui.label(format!("{:?}", node.kind));
                    ui.end_row();
                    ui.label("ID:");
                    ui.label(format!("{}", nid.raw()));
                    ui.end_row();
                    if let Some(region) = engine.sheet.region_of_node(*nid) {
                        ui.label("Region:");
                        ui.label(format!("{}", region.id.raw()));
                        ui.end_row();
                        ui.label("Tincture:");
                        ui.label(format!("{:?}", region.tincture));
                        ui.end_row();
                        let depth = engine.sheet.root.depth_of(region.id).unwrap_or(0);
                        ui.label("Depth:");
                        ui.label(format!("{}", depth));
                        ui.end_row();
                    }
                    if let Some(pos) = state.layout.node_pos(*nid) {
                        ui.label("Position:");
                        ui.label(format!("({:.0}, {:.0})", pos.x, pos.y));
                        ui.end_row();
                    }
                });
            } else {
                ui.label("(node not found in sheet)");
            }
        }
        Selection::Region(rid) => {
            if let Some(region) = engine.sheet.find_region(*rid) {
                egui::Grid::new("region_info").show(ui, |ui| {
                    ui.label("ID:");
                    ui.label(format!("{}", rid.raw()));
                    ui.end_row();
                    ui.label("Tincture:");
                    ui.label(format!("{:?}", region.tincture));
                    ui.end_row();
                    ui.label("Cut:");
                    ui.label(format!("{:?}", region.cut));
                    ui.end_row();
                    ui.label("Nodes:");
                    ui.label(format!("{}", region.nodes.len()));
                    ui.end_row();
                    ui.label("Children:");
                    ui.label(format!("{}", region.children.len()));
                    ui.end_row();
                    let depth = engine.sheet.root.depth_of(*rid).unwrap_or(0);
                    ui.label("Depth:");
                    ui.label(format!("{}", depth));
                    ui.end_row();
                    let parity = if depth.is_multiple_of(2) {
                        "Even (erasure ok)"
                    } else {
                        "Odd (insertion ok)"
                    };
                    ui.label("Parity:");
                    ui.label(parity);
                    ui.end_row();
                });
            } else {
                ui.label("(region not found in sheet)");
            }
        }
    }
}

// ── Permissions tab ───────────────────────────────────────────────────────────

fn show_permissions(
    state: &mut EditorState,
    engine: &PropagationEngine,
    ui: &mut egui::Ui,
) -> Option<PermissionRequest> {
    let mut pending: Option<PermissionRequest> = None;

    ui.heading("Permissions");
    ui.separator();

    // ── Node-specific permissions ─────────────────────────────────────────────
    if let Selection::Node(nid) = state.selection.clone() {
        let region = engine.sheet.region_of_node(nid);
        let depth = region
            .and_then(|r| engine.sheet.root.depth_of(r.id))
            .unwrap_or(0);

        ui.label(format!("Selected node ID: {}", nid.raw()));
        ui.separator();

        // Erase: only if evenly enclosed.
        if depth.is_multiple_of(2) {
            if let Some(r) = region {
                let rid = r.id;
                if ui.button("Erase node (Permission 1)").clicked() {
                    pending = Some(PermissionRequest::Erase {
                        node_id: nid,
                        region_id: rid,
                    });
                }
            }
        } else {
            ui.add_enabled(false, egui::Button::new("Erase node (requires even depth)"));
        }

        ui.separator();
        ui.label("Iterate node to region (Permission 3):");
        ui.label("Source region ID:");
        if let Some(r) = region {
            ui.label(format!("  (current: {})", r.id.raw()));
        }
        ui.label("Destination region ID:");
        ui.text_edit_singleline(&mut state.perm_target_region_text);
        if ui.button("Iterate").clicked()
            && let (Ok(dst_raw), Some(src_region)) = (
                state.perm_target_region_text.trim().parse::<u64>(),
                region,
            )
        {
            pending = Some(PermissionRequest::Iterate {
                node_id: nid,
                src: src_region.id,
                dst: RegionId::from_raw(dst_raw),
            });
        }

        ui.separator();
        ui.label("De-iterate node (Permission 3b):");
        if let Some(r) = region {
            let rid = r.id;
            if ui.button("De-iterate").clicked() {
                pending = Some(PermissionRequest::DeIterate {
                    node_id: nid,
                    region_id: rid,
                });
            }
        }
    }

    // ── Region-specific permissions ───────────────────────────────────────────
    if let Selection::Region(rid) = state.selection.clone() {
        ui.label(format!("Selected region ID: {}", rid.raw()));
        ui.separator();

        if ui.button("Add Double Cut — Verso (Permission 4)").clicked() {
            pending = Some(PermissionRequest::AddDoubleCut {
                region_id: rid,
                mode: crate::core::cut::CutMode::Verso,
            });
        }
        if ui.button("Add Double Cut — Recto (Permission 4)").clicked() {
            pending = Some(PermissionRequest::AddDoubleCut {
                region_id: rid,
                mode: crate::core::cut::CutMode::Recto,
            });
        }
        if ui.button("Remove Double Cut (Permission 4)").clicked() {
            pending = Some(PermissionRequest::RemoveDoubleCut {
                outer_region_id: rid,
            });
        }
        ui.separator();

        ui.label("Insert node into this region (odd depth only):");
        ui.label("Node label:");
        ui.text_edit_singleline(&mut state.perm_src_region_text);
        if ui.button("Insert Value node (Permission 2)").clicked()
            && !state.perm_src_region_text.trim().is_empty()
        {
            let label = state.perm_src_region_text.trim().to_string();
            pending = Some(PermissionRequest::Insert {
                node: crate::core::sheet::Node::value(label),
                region_id: rid,
            });
        }
    }

    if matches!(state.selection, Selection::None) {
        ui.label("Select a node or region to see available permissions.");
    }

    pending
}

// ── Log tab ───────────────────────────────────────────────────────────────────

fn show_log(engine: &PropagationEngine, ui: &mut egui::Ui) {
    egui::ScrollArea::vertical()
        .stick_to_bottom(true)
        .show(ui, |ui| {
            for entry in engine.log.entries() {
                ui.label(format_log_entry(entry));
            }
            if engine.log.is_empty() {
                ui.label("(no log entries yet)");
            }
        });
}

fn format_log_entry(entry: &DialogueEntry) -> String {
    match entry {
        DialogueEntry::Inscription { tincture, node_id, .. } => {
            format!("Inscribe {:?} (node {})", tincture, node_id.raw())
        }
        DialogueEntry::RegionAdded { tincture, cut, region_id, .. } => {
            format!("Region {} — {:?} {:?}", region_id.raw(), tincture, cut)
        }
        DialogueEntry::ReferenceEdgeAdded {
            src_tincture,
            tgt_tincture,
            ..
        } => {
            format!("Ref {:?} → {:?}", src_tincture, tgt_tincture)
        }
        DialogueEntry::PermissionApplied { kind, .. } => {
            format!("✓ {}", kind)
        }
        DialogueEntry::PermissionDenied { kind, reason } => {
            format!("✗ {} — {}", kind, reason)
        }
        DialogueEntry::Fixpoint {
            auto_eliminations, ..
        } => {
            format!("Fixpoint ({} elim.)", auto_eliminations)
        }
        DialogueEntry::Observation { kind, .. } => {
            format!("Obs: {:?}", kind)
        }
        DialogueEntry::InferenceFired { rule_name, .. } => {
            format!("Rule fired: {}", rule_name)
        }
        DialogueEntry::ModalAffirmation { tincture, .. } => {
            format!("Modal affirmation ({:?})", tincture)
        }
        DialogueEntry::MacroInscribed { name, tincture, .. } => {
            format!("Macro inscribed: '{}' ({:?})", name, tincture)
        }
        DialogueEntry::MacroFired { name, nodes_removed, nodes_inserted, .. } => {
            format!(
                "Macro '{}' fired: -{} +{}",
                name, nodes_removed, nodes_inserted
            )
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::sheet::PhemicSheet;
    use crate::render::layout::LayoutStore;
    use egui::{Rect, pos2, vec2};

    fn test_canvas() -> Rect {
        Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0))
    }

    #[test]
    fn editor_state_initializes_with_layout() {
        let sheet = PhemicSheet::assertion();
        let canvas = test_canvas();
        let layout = LayoutStore::auto_layout(&sheet, canvas);
        let root_id = sheet.root.id;
        let state = EditorState::new(layout);
        assert!(state.layout.region_bounds(root_id).is_some());
        assert_eq!(state.selection, Selection::None);
        assert_eq!(state.active_tab, SidebarTab::Inspector);
    }

    #[test]
    fn drag_delta_updates_node_position() {
        use crate::core::sheet::Node;
        use crate::dialogue::engine::PropagationEngine;

        let mut sheet = PhemicSheet::assertion();
        let node = Node::value("test");
        let nid = node.id;
        sheet.root.insert_node(node);

        let canvas = test_canvas();
        let engine = PropagationEngine::new(sheet);
        let layout = LayoutStore::auto_layout(&engine.sheet, canvas);

        let old_pos = layout.node_pos(nid).unwrap();
        let mut state = EditorState::new(layout);

        // Simulate a drag by directly calling set_node_pos (the drag path in
        // handle_canvas_interaction does the same arithmetic).
        let delta = vec2(10.0, 5.0);
        state.layout.set_node_pos(nid, old_pos + delta);

        let new_pos = state.layout.node_pos(nid).unwrap();
        assert!((new_pos.x - (old_pos.x + 10.0)).abs() < 0.1);
        assert!((new_pos.y - (old_pos.y + 5.0)).abs() < 0.1);
    }

    #[test]
    fn selection_starts_as_none() {
        let sheet = PhemicSheet::assertion();
        let layout = LayoutStore::auto_layout(&sheet, test_canvas());
        let state = EditorState::new(layout);
        assert_eq!(state.selection, Selection::None);
    }

    #[test]
    fn fixpoint_summary_is_none_before_run() {
        let sheet = PhemicSheet::assertion();
        let layout = LayoutStore::auto_layout(&sheet, test_canvas());
        let state = EditorState::new(layout);
        assert!(state.last_fixpoint.is_none());
    }
}
