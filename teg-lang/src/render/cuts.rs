/// Cut boundary rendering.
///
/// The two cut modes produce visually distinct boundaries, as Peirce specified:
///
///   Verso cut (modal negation)   → solid closed oval   (unbroken line)
///   Recto cut (factual negation) → dotted closed oval  (finely broken line)
///
/// The shape is semantically free — Peirce used ovals; we use a rounded
/// rectangle as the canonical form. Only the stroke style carries meaning.
///
/// The boundary is drawn on top of the region's interior content, so it
/// reads as the containing wall. The stroke is drawn using the parent
/// painter (not clipped to the region) so the full outline is visible.
use std::f32::consts::FRAC_PI_2;

use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, pos2};

use crate::core::cut::CutMode;

const STROKE_WIDTH:  f32 = 2.0;
const DASH_LENGTH:   f32 = 5.0;
const GAP_LENGTH:    f32 = 4.0;
const MIN_ROUNDING:  f32 = 6.0;
const ROUNDING_FRAC: f32 = 0.2; // rounding = min(width, height) * frac

// ── Public API ─────────────────────────────────────────────────────────────

/// Draw the cut boundary for `mode` around `bounds`.
pub fn draw_cut_boundary(mode: CutMode, bounds: Rect, painter: &Painter) {
    let r = rounding(bounds);
    match mode {
        CutMode::Verso => draw_solid_oval(bounds, r, painter),
        CutMode::Recto => draw_dotted_oval(bounds, r, painter),
    }
}

// ── Solid oval (Verso) ────────────────────────────────────────────────────────

fn draw_solid_oval(bounds: Rect, r: f32, painter: &Painter) {
    painter.rect_stroke(
        bounds,
        CornerRadius::same(r as u8),
        Stroke::new(STROKE_WIDTH, Color32::BLACK),
        StrokeKind::Middle,
    );
}

// ── Dotted oval (Recto) ───────────────────────────────────────────────────────
//
// We approximate the oval as a polygon (many points around the rounded-rect
// perimeter) then feed it to `Shape::dashed_line`, which breaks it into
// alternating drawn/gap segments.

fn draw_dotted_oval(bounds: Rect, r: f32, painter: &Painter) {
    let perimeter = rounded_rect_perimeter(bounds, r, 80);
    let shapes = Shape::dashed_line(
        &perimeter,
        Stroke::new(STROKE_WIDTH, Color32::BLACK),
        DASH_LENGTH,
        GAP_LENGTH,
    );
    painter.extend(shapes);
}

// ── Perimeter geometry ────────────────────────────────────────────────────────

/// Sample `n` points uniformly around the perimeter of a rounded rectangle,
/// closing back to the start.
fn rounded_rect_perimeter(rect: Rect, r: f32, n: usize) -> Vec<Pos2> {
    let r = r.min(rect.width() * 0.49).min(rect.height() * 0.49).max(0.0);
    let mut pts = Vec::with_capacity(n + 1);

    // Four corner arcs, each FRAC_PI_2 radians.
    // Corners: top-right, bottom-right, bottom-left, top-left.
    let corners: [(Pos2, f32, f32); 4] = [
        (pos2(rect.max.x - r, rect.min.y + r), -FRAC_PI_2,  0.0       ), // TR
        (pos2(rect.max.x - r, rect.max.y - r),  0.0,         FRAC_PI_2), // BR
        (pos2(rect.min.x + r, rect.max.y - r),  FRAC_PI_2,   PI        ), // BL
        (pos2(rect.min.x + r, rect.min.y + r),  PI,          3.0*FRAC_PI_2), // TL
    ];

    // Estimate arc length vs. straight-edge length for uniform spacing.
    let arc_len      = FRAC_PI_2 * r;
    let top_len      = rect.width()  - 2.0 * r;
    let side_len     = rect.height() - 2.0 * r;
    let total_len    = 2.0 * (top_len + side_len) + 4.0 * arc_len;

    // Number of points per segment, proportional to length.
    let pts_per_unit = n as f32 / total_len.max(1.0);

    let seg_lengths = [
        arc_len,   // TR arc
        side_len,  // right edge
        arc_len,   // BR arc
        top_len,   // bottom edge (RTL)
        arc_len,   // BL arc
        side_len,  // left edge (BTT)
        arc_len,   // TL arc
        top_len,   // top edge (LTR)
    ];

    // Helper: emit points along a straight edge.
    let emit_straight = |a: Pos2, b: Pos2, count: usize, pts: &mut Vec<Pos2>| {
        for k in 0..count {
            let t = k as f32 / count as f32;
            pts.push(pos2(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t));
        }
    };

    // Walk the perimeter: arc → edge → arc → … (8 segments total).
    for (i, &(center, a0, a1)) in corners.iter().enumerate() {
        // Arc
        let arc_pts = (seg_lengths[i * 2] * pts_per_unit).round() as usize + 1;
        for k in 0..arc_pts {
            let t = k as f32 / arc_pts as f32;
            let ang = a0 + (a1 - a0) * t;
            pts.push(pos2(center.x + r * ang.cos(), center.y + r * ang.sin()));
        }
        // Straight edge after the arc.
        let edge_end = corner_edge_end(i, rect, r);
        let edge_pts = (seg_lengths[i * 2 + 1] * pts_per_unit).round() as usize + 1;
        let arc_end  = pos2(
            center.x + r * a1.cos(),
            center.y + r * a1.sin(),
        );
        emit_straight(arc_end, edge_end, edge_pts, &mut pts);
    }

    // Close the loop.
    if let Some(&first) = pts.first() {
        pts.push(first);
    }
    pts
}

/// The straight-edge endpoint that follows corner `i` (0=TR, 1=BR, 2=BL, 3=TL).
fn corner_edge_end(i: usize, rect: Rect, r: f32) -> Pos2 {
    match i {
        0 => pos2(rect.max.x, rect.max.y - r),   // right edge start (top → bottom)
        1 => pos2(rect.min.x + r, rect.max.y),   // bottom edge start (right → left)
        2 => pos2(rect.min.x, rect.min.y + r),   // left edge start (bottom → top)
        _ => pos2(rect.max.x - r, rect.min.y),   // top edge start (left → right)
    }
}

const PI: f32 = std::f32::consts::PI;

fn rounding(bounds: Rect) -> f32 {
    (bounds.width().min(bounds.height()) * ROUNDING_FRAC).max(MIN_ROUNDING)
}
