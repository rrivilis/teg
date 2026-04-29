/// Heraldic tincture pattern rendering.
///
/// Each tincture is rendered as a filled base color plus an overlay of the
/// corresponding heraldic hatching pattern. The patterns are drawn to the
/// DESIGN.md specification: they are semantically load-bearing, not decorative.
/// The language must be legible in grayscale — hatching carries the meaning,
/// not color alone.
///
/// Pattern summary (per DESIGN.md):
///   Argent          — blank white, no marks
///   Or              — gold fill, fine horizontal dot grid
///   Azure           — horizontal parallel lines
///   Sable           — dense crosshatch (horizontal + vertical)
///   Gules           — vertical parallel lines
///   Purpure         — diagonal lines, NW→SE
///   Vert            — diagonal lines, NE→SW
///   Vair            — arch / bell pattern (alternating rows)
///   PotentCounterPotent — interlocking T shapes
///   Ermine          — spot pattern (ermine marks on white)
use egui::{Color32, Painter, Pos2, Rect, Stroke, pos2};

use crate::core::tincture::Tincture;

// ── Spacing constants ─────────────────────────────────────────────────────────

const HATCH_SPACING: f32  = 9.0;
const HATCH_WEIGHT: f32   = 0.8;
const FUR_CELL: f32       = 18.0; // cell size for fur patterns

// ── Public entry point ────────────────────────────────────────────────────────

/// Fill `bounds` with the base color and overlay the heraldic pattern for `tincture`.
/// The painter is assumed to already clip to this region's bounds.
pub fn paint_tincture(tincture: Tincture, bounds: Rect, painter: &Painter) {
    painter.rect_filled(bounds, 0.0, base_color(tincture));
    paint_pattern(tincture, bounds, painter);
}

// ── Base colours ──────────────────────────────────────────────────────────────

fn base_color(tincture: Tincture) -> Color32 {
    match tincture {
        Tincture::Argent             => Color32::from_rgb(255, 255, 255),
        Tincture::Or                 => Color32::from_rgb(255, 218,   0),
        Tincture::Azure              => Color32::from_rgb(210, 225, 255),
        Tincture::Sable              => Color32::from_rgb( 36,  36,  36),
        Tincture::Gules              => Color32::from_rgb(255, 210, 210),
        Tincture::Purpure            => Color32::from_rgb(235, 210, 255),
        Tincture::Vert               => Color32::from_rgb(210, 245, 210),
        Tincture::Vair               => Color32::from_rgb(220, 232, 255),
        Tincture::PotentCounterPotent=> Color32::from_rgb(225, 225, 225),
        Tincture::Ermine             => Color32::from_rgb(255, 255, 255),
    }
}

// ── Pattern dispatch ──────────────────────────────────────────────────────────

fn paint_pattern(tincture: Tincture, bounds: Rect, painter: &Painter) {
    match tincture {
        Tincture::Argent => {}
        Tincture::Or     => paint_dot_grid(bounds, painter, Color32::from_rgb(160, 120, 0)),
        Tincture::Azure  => {
            paint_h_lines(bounds, painter, Color32::from_rgb(0, 60, 200))
        }
        Tincture::Sable  => {
            paint_h_lines(bounds, painter, Color32::from_rgb(80, 80, 80));
            paint_v_lines(bounds, painter, Color32::from_rgb(80, 80, 80));
        }
        Tincture::Gules   => paint_v_lines(bounds, painter, Color32::from_rgb(180, 0, 0)),
        Tincture::Purpure => paint_diag(bounds, painter, Color32::from_rgb(100, 0, 140), true),
        Tincture::Vert    => paint_diag(bounds, painter, Color32::from_rgb(0, 120, 0),   false),
        Tincture::Vair               => paint_vair(bounds, painter),
        Tincture::PotentCounterPotent=> paint_potent(bounds, painter),
        Tincture::Ermine             => paint_ermine(bounds, painter),
    }
}

// ── Metal patterns ────────────────────────────────────────────────────────────

fn paint_dot_grid(bounds: Rect, painter: &Painter, color: Color32) {
    let half = HATCH_SPACING * 0.5;
    let mut y = bounds.min.y + half;
    while y < bounds.max.y {
        let mut x = bounds.min.x + half;
        while x < bounds.max.x {
            painter.circle_filled(pos2(x, y), 1.0, color);
            x += HATCH_SPACING;
        }
        y += HATCH_SPACING;
    }
}

// ── Colour patterns ───────────────────────────────────────────────────────────

fn paint_h_lines(bounds: Rect, painter: &Painter, color: Color32) {
    let stroke = Stroke::new(HATCH_WEIGHT, color);
    let mut y = bounds.min.y + HATCH_SPACING;
    while y < bounds.max.y {
        painter.line_segment([pos2(bounds.min.x, y), pos2(bounds.max.x, y)], stroke);
        y += HATCH_SPACING;
    }
}

fn paint_v_lines(bounds: Rect, painter: &Painter, color: Color32) {
    let stroke = Stroke::new(HATCH_WEIGHT, color);
    let mut x = bounds.min.x + HATCH_SPACING;
    while x < bounds.max.x {
        painter.line_segment([pos2(x, bounds.min.y), pos2(x, bounds.max.y)], stroke);
        x += HATCH_SPACING;
    }
}

/// `forward = true`  → NW→SE lines (Purpure)
/// `forward = false` → NE→SW lines (Vert)
fn paint_diag(bounds: Rect, painter: &Painter, color: Color32, forward: bool) {
    let stroke = Stroke::new(HATCH_WEIGHT, color);
    let w = bounds.width();
    let h = bounds.height();
    // Number of diagonal lines needed to cover the whole rect.
    let count = ((w + h) / HATCH_SPACING) as i32 + 4;

    for i in -2..count {
        let offset = i as f32 * HATCH_SPACING;
        if forward {
            // y = x - offset  (NW→SE)
            let (p0, p1) = clip_line_to_rect(
                pos2(bounds.min.x, bounds.min.y + offset),
                pos2(bounds.max.x, bounds.min.y + offset + w),
                bounds,
            );
            if let (Some(a), Some(b)) = (p0, p1) {
                painter.line_segment([a, b], stroke);
            }
        } else {
            // y = -x + offset (NE→SW)
            let (p0, p1) = clip_line_to_rect(
                pos2(bounds.min.x, bounds.max.y - offset),
                pos2(bounds.max.x, bounds.max.y - offset - w),
                bounds,
            );
            if let (Some(a), Some(b)) = (p0, p1) {
                painter.line_segment([a, b], stroke);
            }
        }
    }
}

// ── Fur patterns ──────────────────────────────────────────────────────────────

fn paint_vair(bounds: Rect, painter: &Painter) {
    // Alternating rows of arch shapes (bell / shield silhouettes).
    let stroke = Stroke::new(1.2, Color32::from_rgb(0, 40, 160));
    let cw = FUR_CELL;           // cell width
    let ch = FUR_CELL * 0.75;   // cell height
    let segs = 6;                // segments per arch

    let mut row = 0i32;
    let mut y = bounds.min.y;
    while y < bounds.max.y {
        let x_shift = if row % 2 == 0 { 0.0 } else { cw * 0.5 };
        let mut x = bounds.min.x - cw + x_shift;
        while x < bounds.max.x + cw {
            // Draw an inverted-U arch from (x, y+ch) over the top (x+cw/2, y).
            let pts: Vec<Pos2> = (0..=segs)
                .map(|k| {
                    let t = k as f32 / segs as f32; // 0..1
                    // Parametric: quadratic arc
                    let bx = x + t * cw;
                    // Parabola: y_local = ch*(4t(1-t)) gives peak at t=0.5
                    let by = y + ch - ch * 4.0 * t * (1.0 - t);
                    pos2(bx, by)
                })
                .collect();
            for pair in pts.windows(2) {
                painter.line_segment([pair[0], pair[1]], stroke);
            }
            // Vertical sides
            painter.line_segment([pos2(x, y + ch), pos2(x, y + ch)], stroke);
            x += cw;
        }
        y += ch;
        row += 1;
    }
}

fn paint_ermine(bounds: Rect, painter: &Painter) {
    // Ermine: small heraldic spot marks on white.
    // Each mark = a short vertical dash + two flanking dots + a small crossbar.
    let mark_color = Color32::from_rgb(20, 20, 20);
    let spacing = FUR_CELL;

    let mut row = 0i32;
    let mut y = bounds.min.y + spacing;
    while y < bounds.max.y {
        let x_shift = if row % 2 == 0 { 0.0 } else { spacing * 0.5 };
        let mut x = bounds.min.x + spacing * 0.5 + x_shift;
        while x < bounds.max.x {
            let s = 3.0_f32;
            // Vertical stem
            painter.line_segment(
                [pos2(x, y - s * 2.0), pos2(x, y + s * 0.5)],
                Stroke::new(1.5, mark_color),
            );
            // Cross bar
            painter.line_segment(
                [pos2(x - s, y - s), pos2(x + s, y - s)],
                Stroke::new(1.0, mark_color),
            );
            // Two flanking dots (the "spots")
            painter.circle_filled(pos2(x - s * 1.5, y - s * 0.2), 1.5, mark_color);
            painter.circle_filled(pos2(x + s * 1.5, y - s * 0.2), 1.5, mark_color);
            x += spacing;
        }
        y += spacing;
        row += 1;
    }
}

fn paint_potent(bounds: Rect, painter: &Painter) {
    // Potent-counter-potent: interlocking T shapes, alternating up/down.
    let cw = FUR_CELL;
    let ch = FUR_CELL * 0.6;
    let stroke = Stroke::new(1.5, Color32::from_rgb(40, 40, 40));

    let mut row = 0i32;
    let mut y = bounds.min.y;
    while y < bounds.max.y {
        let x_shift = if row % 2 == 0 { 0.0 } else { cw * 0.5 };
        let up = row % 2 == 0;
        let mut x = bounds.min.x + x_shift;
        while x < bounds.max.x {
            if up {
                // T pointing up: bar at top, stem down
                painter.line_segment([pos2(x, y),       pos2(x + cw, y)],            stroke);
                painter.line_segment([pos2(x + cw*0.5, y), pos2(x + cw*0.5, y + ch)], stroke);
            } else {
                // T pointing down: bar at bottom, stem up
                painter.line_segment([pos2(x, y + ch),  pos2(x + cw, y + ch)],       stroke);
                painter.line_segment([pos2(x + cw*0.5, y), pos2(x + cw*0.5, y + ch)], stroke);
            }
            x += cw;
        }
        y += ch;
        row += 1;
    }
}

// ── Geometry helper ───────────────────────────────────────────────────────────

/// Clip the line segment (p0→p1) to the rectangle, returning the clipped endpoints.
/// Returns (None, None) if the segment lies entirely outside the rect.
fn clip_line_to_rect(p0: Pos2, p1: Pos2, rect: Rect) -> (Option<Pos2>, Option<Pos2>) {
    // Cohen-Sutherland line clipping.
    let (mut x0, mut y0) = (p0.x, p0.y);
    let (mut x1, mut y1) = (p1.x, p1.y);

    let xmin = rect.min.x;
    let xmax = rect.max.x;
    let ymin = rect.min.y;
    let ymax = rect.max.y;

    let code = |x: f32, y: f32| -> u8 {
        let mut c = 0u8;
        if x < xmin { c |= 1; }
        if x > xmax { c |= 2; }
        if y < ymin { c |= 4; }
        if y > ymax { c |= 8; }
        c
    };

    let mut c0 = code(x0, y0);
    let mut c1 = code(x1, y1);

    loop {
        if c0 | c1 == 0 {
            // Both inside.
            return (Some(pos2(x0, y0)), Some(pos2(x1, y1)));
        }
        if c0 & c1 != 0 {
            // Both outside on the same side.
            return (None, None);
        }
        // Pick the outside point and clip.
        let cout = if c0 != 0 { c0 } else { c1 };
        let dx = x1 - x0;
        let dy = y1 - y0;
        let (x, y) = if cout & 8 != 0 {
            (x0 + dx * (ymax - y0) / dy, ymax)
        } else if cout & 4 != 0 {
            (x0 + dx * (ymin - y0) / dy, ymin)
        } else if cout & 2 != 0 {
            (xmax, y0 + dy * (xmax - x0) / dx)
        } else {
            (xmin, y0 + dy * (xmin - x0) / dx)
        };
        if cout == c0 {
            (x0, y0) = (x, y);
            c0 = code(x0, y0);
        } else {
            (x1, y1) = (x, y);
            c1 = code(x1, y1);
        }
    }
}
