/// The immediate-mode Phemic sheet renderer.
///
/// `render_sheet` traverses the live `PhemicSheet` and produces pixels
/// directly from the data. There is no separate view state, no synchronisation,
/// no retained scene graph. Each call rebuilds the entire visual representation
/// from the current sheet and layout.
///
/// This realises the DESIGN.md commitment: "the sheet is the program and the
/// render pass is the evaluation."
///
/// Render order per region (depth-first):
///   1. Fill with heraldic tincture pattern (clipped to region bounds).
///   2. Draw intra-region nodes.
///   3. Draw intra-region edges.
///   4. Recurse into child regions (drawn on top).
///   5. Draw cut boundary outline (drawn last so it sits on top of content).
///
/// After the full tree: cross-region reference edges are drawn over everything,
/// since they span multiple regions and must not be clipped to any single one.
use egui::{Align2, Color32, FontId, Painter, Stroke, StrokeKind};

use crate::core::sheet::{PhemicSheet, Region, SheetMode};
use crate::render::{
    cuts, edges::{self, EdgeRenderConfig},
    layout::LayoutStore,
    tinctures,
};

// ── Configuration ─────────────────────────────────────────────────────────────

/// Rendering parameters. All sizes in logical pixels.
#[derive(Debug, Clone)]
pub struct RenderConfig {
    pub node_radius:     f32,
    pub stroke_width:    f32,
    pub font_size:       f32,
    pub arrow_size:      f32,
    pub ref_dash:        f32,
    pub ref_gap:         f32,
    /// Width of the rim border drawn around the sheet.
    pub rim_width:       f32,
}

impl Default for RenderConfig {
    fn default() -> Self {
        Self {
            node_radius:  14.0,
            stroke_width:  1.5,
            font_size:    11.0,
            arrow_size:    7.0,
            ref_dash:     10.0,
            ref_gap:       4.0,
            rim_width:     4.0,
        }
    }
}

impl RenderConfig {
    fn as_edge_cfg(&self) -> EdgeRenderConfig {
        EdgeRenderConfig {
            node_radius:  self.node_radius,
            stroke_width: self.stroke_width,
            font_size:    self.font_size,
            arrow_size:   self.arrow_size,
            dash_length:  self.ref_dash,
            gap_length:   self.ref_gap,
        }
    }
}

// ── Public entry point ────────────────────────────────────────────────────────

/// Render the complete Phemic sheet onto `painter`.
///
/// `layout` must have been computed (via `LayoutStore::auto_layout` or manually)
/// before calling this. Regions or nodes absent from the layout are silently
/// skipped — the renderer never panics on incomplete layout data.
pub fn render_sheet(
    sheet:  &PhemicSheet,
    layout: &LayoutStore,
    painter: &Painter,
    config: &RenderConfig,
) {
    // ── Rim border ────────────────────────────────────────────────────────────
    // The rim tincture determines the illocutionary force of the whole sheet.
    // We draw a prominent border in the sheet-mode colour so it is always visible.
    if let Some(root_bounds) = layout.region_bounds(sheet.root.id) {
        let rim_color = rim_color(sheet.mode);
        painter.rect_stroke(
            root_bounds.expand(config.rim_width * 0.5),
            0.0,
            Stroke::new(config.rim_width, rim_color),
            StrokeKind::Middle,
        );

        // Sheet-mode label in the top-left corner of the canvas.
        painter.text(
            root_bounds.min + egui::vec2(4.0, -config.font_size - 4.0),
            Align2::LEFT_BOTTOM,
            sheet_mode_label(sheet.mode),
            FontId::proportional(config.font_size * 0.85),
            rim_color,
        );
    }

    // ── Region tree ───────────────────────────────────────────────────────────
    render_region(&sheet.root, layout, painter, config);

    // ── Cross-region reference edges ──────────────────────────────────────────
    // Drawn last and unclipped so they span cut boundaries clearly.
    let ecfg = config.as_edge_cfg();
    for ref_edge in &sheet.cross_edges {
        edges::render_reference_edge(ref_edge, layout, painter, &ecfg);
    }

    // ── Macro overlay ─────────────────────────────────────────────────────────
    // If macros are inscribed, render a small floating panel listing them
    // in the bottom-left corner of the canvas so they are always visible.
    if !sheet.macros.is_empty()
        && let Some(root_bounds) = layout.region_bounds(sheet.root.id)
    {
        render_macro_panel(&sheet.macros, root_bounds, painter, config);
    }
}

fn render_macro_panel(
    macros: &[crate::core::pattern::MacroDef],
    canvas: egui::Rect,
    painter: &Painter,
    config: &RenderConfig,
) {
    let line_h = config.font_size + 4.0;
    let pad    = 6.0;
    let w      = 220.0;
    let h      = pad * 2.0 + line_h * (1 + macros.len()) as f32;
    let origin = egui::pos2(
        canvas.min.x + 8.0,
        canvas.max.y - h - 8.0,
    );
    let panel = egui::Rect::from_min_size(origin, egui::vec2(w, h));

    // Background
    painter.rect_filled(panel, 4.0, Color32::from_rgba_premultiplied(240, 240, 255, 220));
    painter.rect_stroke(
        panel,
        4.0,
        Stroke::new(1.0, Color32::from_rgb(100, 100, 200)),
        StrokeKind::Middle,
    );

    // Header
    painter.text(
        origin + egui::vec2(pad, pad),
        Align2::LEFT_TOP,
        "Macros:",
        FontId::proportional(config.font_size * 0.85),
        Color32::from_rgb(60, 60, 160),
    );

    // One line per macro
    for (i, m) in macros.iter().enumerate() {
        use crate::core::tincture::TinctureClass;
        let strength = match m.tincture.class() {
            TinctureClass::Fur   => "[auto]",
            TinctureClass::Color => "[manual]",
            TinctureClass::Metal => "[once]",
        };
        let label = format!("  {} {} {:?}", m.name, strength, m.tincture);
        painter.text(
            origin + egui::vec2(pad, pad + line_h * (1 + i) as f32),
            Align2::LEFT_TOP,
            &label,
            FontId::proportional(config.font_size * 0.8),
            Color32::from_rgb(40, 40, 40),
        );
    }
}

// ── Region traversal ──────────────────────────────────────────────────────────

fn render_region(
    region: &Region,
    layout: &LayoutStore,
    painter: &Painter,
    config: &RenderConfig,
) {
    let Some(bounds) = layout.region_bounds(region.id) else {
        return; // not in layout — skip
    };

    // 1. Fill with heraldic tincture pattern, clipped to this region.
    //    The clip prevents colour from bleeding into neighbouring regions.
    let clipped = painter.with_clip_rect(bounds);
    tinctures::paint_tincture(region.tincture, bounds, &clipped);

    // 2 & 3. Draw nodes and edges on the *unclipped* painter so that node
    //    labels are never trimmed at region boundaries.  The cut boundary
    //    drawn in step 5 (always last, always on top) visually delimits the
    //    region even if a label extends a few pixels beyond it.
    let ecfg = config.as_edge_cfg();
    for node in &region.nodes {
        if let Some(pos) = layout.node_pos(node.id) {
            edges::render_node(node, pos, painter, &ecfg);
        }
    }
    for edge in &region.edges {
        edges::render_edge(edge, layout, painter, &ecfg);
    }

    // 4. Recurse into child regions (drawn on top of this region's content).
    for child in &region.children {
        render_region(child, layout, painter, config);
    }

    // 5. Draw the cut boundary (on top of everything, using the unclipped painter).
    if let Some(cut) = region.cut {
        cuts::draw_cut_boundary(cut, bounds, painter);
    }
}

// ── Sheet-mode helpers ────────────────────────────────────────────────────────

fn rim_color(mode: SheetMode) -> Color32 {
    match mode {
        SheetMode::Assertion    => Color32::from_rgb( 60,  60,  60), // dark gray
        SheetMode::Interrogation=> Color32::from_rgb(  0,  80, 180), // blue
        SheetMode::Destination  => Color32::from_rgb(  0, 120,  50), // dark green
    }
}

fn sheet_mode_label(mode: SheetMode) -> &'static str {
    match mode {
        SheetMode::Assertion    => "Sheet of Assertion",
        SheetMode::Interrogation=> "Sheet of Interrogation",
        SheetMode::Destination  => "Sheet of Destination",
    }
}
