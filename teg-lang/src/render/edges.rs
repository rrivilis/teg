/// Node and edge rendering.
///
/// Nodes:
///   Value     — filled circle with centered label
///   Predicate — circle (thicker stroke) with centered label
///   Action    — rounded square with centered label
///
/// Intra-region edges:
///   Identity   — plain line between two nodes
///   Dependency — directed line (arrow at target)
///
/// Cross-region reference edges:
///   Metal→Color — dashed line, blue tint
///   Color→Fur   — dashed line, red tint
///   Metal→Fur   — dashed line, purple tint (annotated skip-level)
///
/// Reference edges are visually distinct from the dotted cut boundary:
/// the cut boundary is dotted (equal dot/gap); reference edges are dashed
/// (longer dash, shorter gap, and colored).
use egui::{
    Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, pos2,
};

use crate::core::sheet::{Edge, Node, ReferenceEdge};
use crate::core::tincture::TinctureClass;
use crate::render::layout::LayoutStore;

// ── Configuration ─────────────────────────────────────────────────────────────

pub struct EdgeRenderConfig {
    pub node_radius:     f32,
    pub stroke_width:    f32,
    pub font_size:       f32,
    pub arrow_size:      f32,
    pub dash_length:     f32,
    pub gap_length:      f32,
}

impl Default for EdgeRenderConfig {
    fn default() -> Self {
        Self {
            node_radius:  14.0,
            stroke_width:  1.5,
            font_size:    11.0,
            arrow_size:    7.0,
            dash_length:  10.0,
            gap_length:    4.0,
        }
    }
}

// ── Nodes ─────────────────────────────────────────────────────────────────────

pub fn render_node(node: &Node, pos: Pos2, painter: &Painter, cfg: &EdgeRenderConfig) {
    use crate::core::sheet::NodeKind;

    let r    = cfg.node_radius;
    let fill = Color32::WHITE;
    let ink  = Color32::BLACK;

    match node.kind {
        NodeKind::Value => {
            painter.circle_filled(pos, r, fill);
            painter.circle_stroke(pos, r, Stroke::new(cfg.stroke_width, ink));
        }
        NodeKind::Predicate => {
            painter.circle_filled(pos, r, fill);
            painter.circle_stroke(pos, r, Stroke::new(cfg.stroke_width * 2.0, ink));
        }
        NodeKind::Action => {
            let rect = Rect::from_center_size(pos, Vec2::splat(r * 2.0));
            painter.rect_filled(rect, 4.0, fill);
            painter.rect_stroke(rect, 4.0, Stroke::new(cfg.stroke_width * 1.5, ink), StrokeKind::Middle);
        }
        NodeKind::Modal => {
            // Double-bordered circle: outer thick ring + inner thinner ring.
            // Visually indicates □_t(G) — an explicit modal necessity node.
            painter.circle_filled(pos, r, fill);
            painter.circle_stroke(pos, r, Stroke::new(cfg.stroke_width * 3.0, ink));
            painter.circle_stroke(pos, r * 0.75, Stroke::new(cfg.stroke_width, ink));
        }
    }

    painter.text(
        pos,
        Align2::CENTER_CENTER,
        &node.label,
        FontId::proportional(cfg.font_size),
        ink,
    );
}

// ── Intra-region edges ────────────────────────────────────────────────────────

pub fn render_edge(edge: &Edge, layout: &LayoutStore, painter: &Painter, cfg: &EdgeRenderConfig) {
    let (src_id, tgt_id, directed) = match edge {
        Edge::Identity   { src, tgt, .. } => (*src, *tgt, false),
        Edge::Dependency { src, tgt, .. } => (*src, *tgt, true),
    };

    let (Some(src_pos), Some(tgt_pos)) = (layout.node_pos(src_id), layout.node_pos(tgt_id)) else {
        return; // one or both nodes not laid out — skip
    };

    let stroke = Stroke::new(cfg.stroke_width, Color32::BLACK);

    // Shorten the line so it doesn't overlap the node circles.
    let (p0, p1) = shorten(src_pos, tgt_pos, cfg.node_radius + 2.0);

    painter.line_segment([p0, p1], stroke);

    if directed {
        draw_arrowhead(p1, tgt_pos, cfg.arrow_size, stroke, painter);
    }
}

// ── Cross-region reference edges ──────────────────────────────────────────────

pub fn render_reference_edge(
    edge: &ReferenceEdge,
    layout: &LayoutStore,
    painter: &Painter,
    cfg: &EdgeRenderConfig,
) {
    let (Some(src_pos), Some(tgt_pos)) =
        (layout.node_pos(edge.src), layout.node_pos(edge.tgt))
    else {
        return;
    };

    let color = reference_edge_color(edge.src_tincture.class(), edge.tgt_tincture.class());
    let stroke = Stroke::new(cfg.stroke_width, color);

    let (p0, p1) = shorten(src_pos, tgt_pos, cfg.node_radius + 2.0);

    // Reference edges are dashed — distinct from dotted cut boundaries.
    let shapes = Shape::dashed_line(&[p0, p1], stroke, cfg.dash_length, cfg.gap_length);
    painter.extend(shapes);

    // Small label at midpoint indicating the crossing direction.
    let mid = midpoint(p0, p1);
    let label = reference_label(edge.src_tincture.class(), edge.tgt_tincture.class());
    painter.text(
        mid + Vec2::new(0.0, -8.0),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(8.0),
        color,
    );
}

// ── Geometry helpers ──────────────────────────────────────────────────────────

/// Shorten a line segment so both endpoints are pulled in by `amount`.
fn shorten(a: Pos2, b: Pos2, amount: f32) -> (Pos2, Pos2) {
    let d = b - a;
    let len = d.length();
    if len < amount * 2.0 + 1.0 {
        return (a, b); // segment too short to shorten
    }
    let unit = d / len;
    (a + unit * amount, b - unit * amount)
}

fn midpoint(a: Pos2, b: Pos2) -> Pos2 {
    pos2((a.x + b.x) * 0.5, (a.y + b.y) * 0.5)
}

fn draw_arrowhead(tip: Pos2, from: Pos2, size: f32, stroke: Stroke, painter: &Painter) {
    let d = (tip - from).normalized();
    let perp = Vec2::new(-d.y, d.x);
    let base = tip - d * size;
    let left  = base + perp * (size * 0.5);
    let right = base - perp * (size * 0.5);
    painter.line_segment([tip, left],  stroke);
    painter.line_segment([tip, right], stroke);
}

// ── Reference edge colour and label ──────────────────────────────────────────

fn reference_edge_color(src: TinctureClass, tgt: TinctureClass) -> Color32 {
    match (src, tgt) {
        (TinctureClass::Metal, TinctureClass::Color) => Color32::from_rgb(0,  80, 200), // blue
        (TinctureClass::Color, TinctureClass::Fur)   => Color32::from_rgb(180, 0,  0),  // red
        (TinctureClass::Metal, TinctureClass::Fur)   => Color32::from_rgb(120, 0, 160), // purple
        _                                            => Color32::DARK_GRAY,
    }
}

fn reference_label(src: TinctureClass, tgt: TinctureClass) -> &'static str {
    match (src, tgt) {
        (TinctureClass::Metal, TinctureClass::Color) => "ref(act->pos)",
        (TinctureClass::Color, TinctureClass::Fur)   => "ref(pos->nec)",
        (TinctureClass::Metal, TinctureClass::Fur)   => "ref(act->nec)",
        _                                            => "ref",
    }
}
