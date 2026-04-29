/**
 * Heraldic tincture fills for SVG regions.
 *
 * Each tincture is rendered as a `<pattern>` element in the SVG `<defs>`.
 * Pattern IDs are stable strings so they can be referenced as `fill="url(#...)"`.
 *
 * Rendering conventions follow classical heraldry, adapted for screen display:
 *   - Metals (Argent, Or) are solid fills.
 *   - Colors are solid fills with a distinctive hue; hatching lines are drawn
 *     on top by `applyHatching()` for a secondary-pass heraldic look.
 *   - Furs use repeating geometric tile patterns (bell, T-shape, spot).
 *
 * All patterns are registered lazily into the SVG's `<defs>` on first use.
 */

import type { TinctureStr } from "../loro-schema.js";

// ── Base fill colours ─────────────────────────────────────────────────────────

/** Solid base fill for each tincture. Used as the region background. */
export const TINCTURE_FILL: Record<TinctureStr, string> = {
  // Metals
  argent:               "#f8f8f8",   // near-white
  or:                   "#f5d76e",   // gold-yellow
  // Colors
  azure:                "#6ea8d4",   // heraldic blue
  sable:                "#2c2c2c",   // near-black
  gules:                "#c43a3a",   // heraldic red
  purpure:              "#7b4ea0",   // heraldic purple
  vert:                 "#4a9960",   // heraldic green
  // Furs
  vair:                 "#d4e8f5",   // pale blue base (bell pattern on top)
  potent_counter_potent:"#e8d4f5",   // pale purple base (T-shape on top)
  ermine:               "#f8f8f0",   // cream base (spot pattern on top)
};

/** Stroke colour for cut boundaries per tincture. */
export const TINCTURE_STROKE: Record<TinctureStr, string> = {
  argent:               "#888",
  or:                   "#b8860b",
  azure:                "#2166ac",
  sable:                "#111",
  gules:                "#8b0000",
  purpure:              "#4b0082",
  vert:                 "#006400",
  vair:                 "#2166ac",
  potent_counter_potent:"#4b0082",
  ermine:               "#333",
};

/** Semantic label for each tincture (for accessibility / inspector display). */
export const TINCTURE_LABEL: Record<TinctureStr, string> = {
  argent:               "Argent — actuality",
  or:                   "Or — named actuality",
  azure:                "Azure — logical possibility",
  sable:                "Sable — epistemic possibility",
  gules:                "Gules — metaphysical possibility",
  purpure:              "Purpure — ability",
  vert:                 "Vert — interrogative",
  vair:                 "Vair — deontic necessity",
  potent_counter_potent:"Potent-counter-potent — causal necessity",
  ermine:               "Ermine — logical necessity",
};

// ── SVG <defs> pattern registration ──────────────────────────────────────────

const REGISTERED_PATTERNS = new Set<string>();

/**
 * Ensure the heraldic `<pattern>` for `tincture` exists in `defs`.
 * Idempotent — safe to call on every render pass.
 */
export function ensurePattern(defs: SVGDefsElement, tincture: TinctureStr): void {
  const id = patternId(tincture);
  if (REGISTERED_PATTERNS.has(id)) return;
  REGISTERED_PATTERNS.add(id);

  const pat = buildPattern(tincture);
  if (pat) defs.appendChild(pat);
}

/** The SVG fill reference string, e.g. `url(#teg-pat-azure)`. */
export function patternFill(tincture: TinctureStr): string {
  return `url(#${patternId(tincture)})`;
}

function patternId(t: TinctureStr): string {
  return `teg-pat-${t.replace(/_/g, "-")}`;
}

// ── Pattern builders ──────────────────────────────────────────────────────────

function buildPattern(t: TinctureStr): SVGPatternElement | null {
  switch (t) {
    case "azure":   return hatchPattern(t, 0);     // horizontal lines
    case "sable":   return hatchPattern(t, 45, true); // crosshatch
    case "gules":   return hatchPattern(t, 90);    // vertical lines
    case "purpure": return hatchPattern(t, -45);   // diagonal
    case "vert":    return hatchPattern(t, 45);    // alt diagonal
    case "vair":    return vairPattern();
    case "potent_counter_potent": return potentPattern();
    case "ermine":  return erminePattern();
    default:        return null; // metals: plain fill, no pattern needed
  }
}

/** SVG pattern with evenly spaced parallel lines. */
function hatchPattern(
  t: TinctureStr,
  angleDeg: number,
  crosshatch = false,
): SVGPatternElement {
  const id   = patternId(t);
  const base = TINCTURE_FILL[t];
  const line = TINCTURE_STROKE[t];
  const size = 10;

  const pat = svgEl<SVGPatternElement>("pattern");
  pat.setAttribute("id", id);
  pat.setAttribute("width",  String(size));
  pat.setAttribute("height", String(size));
  pat.setAttribute("patternUnits", "userSpaceOnUse");
  pat.setAttribute("patternTransform", `rotate(${angleDeg})`);

  // Base fill rect
  const bg = svgEl<SVGRectElement>("rect");
  bg.setAttribute("width",  String(size));
  bg.setAttribute("height", String(size));
  bg.setAttribute("fill", base);
  pat.appendChild(bg);

  // Primary hatch line
  const l1 = svgEl<SVGLineElement>("line");
  l1.setAttribute("x1", "0"); l1.setAttribute("y1", "0");
  l1.setAttribute("x2", String(size)); l1.setAttribute("y2", "0");
  l1.setAttribute("stroke", line); l1.setAttribute("stroke-width", "1");
  pat.appendChild(l1);

  if (crosshatch) {
    const l2 = svgEl<SVGLineElement>("line");
    l2.setAttribute("x1", "0"); l2.setAttribute("y1", "0");
    l2.setAttribute("x2", "0"); l2.setAttribute("y2", String(size));
    l2.setAttribute("stroke", line); l2.setAttribute("stroke-width", "1");
    pat.appendChild(l2);
  }

  return pat;
}

/** Vair: alternating blue/white bell shapes. Simplified as a checkerboard of
 *  arched tiles to keep the SVG pattern self-contained. */
function vairPattern(): SVGPatternElement {
  const id   = patternId("vair");
  const size = 16;
  const pat  = svgEl<SVGPatternElement>("pattern");
  pat.setAttribute("id", id);
  pat.setAttribute("width",  String(size));
  pat.setAttribute("height", String(size));
  pat.setAttribute("patternUnits", "userSpaceOnUse");

  const bg = svgEl<SVGRectElement>("rect");
  bg.setAttribute("width", String(size)); bg.setAttribute("height", String(size));
  bg.setAttribute("fill", "#d4e8f5");
  pat.appendChild(bg);

  // Two arcs forming a simplified bell tile
  const arc1 = svgEl<SVGPathElement>("path");
  arc1.setAttribute("d", `M0,${size/2} Q${size/4},0 ${size/2},${size/2}`);
  arc1.setAttribute("fill", "#2166ac"); arc1.setAttribute("stroke", "none");
  pat.appendChild(arc1);

  const arc2 = svgEl<SVGPathElement>("path");
  arc2.setAttribute("d", `M${size/2},${size/2} Q${3*size/4},0 ${size},${size/2}`);
  arc2.setAttribute("fill", "#2166ac"); arc2.setAttribute("stroke", "none");
  pat.appendChild(arc2);

  return pat;
}

/** Potent-counter-potent: repeating T shapes. */
function potentPattern(): SVGPatternElement {
  const id   = patternId("potent_counter_potent");
  const s    = 14;
  const pat  = svgEl<SVGPatternElement>("pattern");
  pat.setAttribute("id", id);
  pat.setAttribute("width",  String(s));
  pat.setAttribute("height", String(s));
  pat.setAttribute("patternUnits", "userSpaceOnUse");

  const bg = svgEl<SVGRectElement>("rect");
  bg.setAttribute("width", String(s)); bg.setAttribute("height", String(s));
  bg.setAttribute("fill", "#e8d4f5");
  pat.appendChild(bg);

  // T-cap
  const cap = svgEl<SVGRectElement>("rect");
  cap.setAttribute("x", "1"); cap.setAttribute("y", "1");
  cap.setAttribute("width", String(s - 2)); cap.setAttribute("height", "4");
  cap.setAttribute("fill", "#4b0082");
  pat.appendChild(cap);

  // T-stem
  const stem = svgEl<SVGRectElement>("rect");
  const sw = Math.floor(s / 3);
  stem.setAttribute("x", String(Math.floor((s - sw) / 2)));
  stem.setAttribute("y", "5");
  stem.setAttribute("width", String(sw));
  stem.setAttribute("height", String(s - 6));
  stem.setAttribute("fill", "#4b0082");
  pat.appendChild(stem);

  return pat;
}

/** Ermine: cream with small dark spots. */
function erminePattern(): SVGPatternElement {
  const id  = patternId("ermine");
  const s   = 14;
  const pat = svgEl<SVGPatternElement>("pattern");
  pat.setAttribute("id", id);
  pat.setAttribute("width",  String(s));
  pat.setAttribute("height", String(s));
  pat.setAttribute("patternUnits", "userSpaceOnUse");

  const bg = svgEl<SVGRectElement>("rect");
  bg.setAttribute("width", String(s)); bg.setAttribute("height", String(s));
  bg.setAttribute("fill", "#f8f8f0");
  pat.appendChild(bg);

  // Central spot
  const spot = svgEl<SVGEllipseElement>("ellipse");
  spot.setAttribute("cx", String(s / 2)); spot.setAttribute("cy", String(s / 2));
  spot.setAttribute("rx", "2"); spot.setAttribute("ry", "3");
  spot.setAttribute("fill", "#222");
  pat.appendChild(spot);

  // Two small side dots
  for (const dx of [-4, 4]) {
    const d = svgEl<SVGCircleElement>("circle");
    d.setAttribute("cx", String(s / 2 + dx)); d.setAttribute("cy", String(s / 2 + 2));
    d.setAttribute("r", "1.2"); d.setAttribute("fill", "#222");
    pat.appendChild(d);
  }

  return pat;
}

// ── Utility ───────────────────────────────────────────────────────────────────

function svgEl<T extends SVGElement>(tag: string): T {
  return document.createElementNS("http://www.w3.org/2000/svg", tag) as T;
}
