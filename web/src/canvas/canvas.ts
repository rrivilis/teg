/**
 * TEG-Lang SVG canvas renderer.
 *
 * Renders the Phemic sheet as raw SVG in the light DOM. Each call to
 * `render()` rebuilds the SVG element tree from the current Loro doc state
 * and layout positions. Rendering is fast enough for interactive use (~60fps)
 * because the SVG element count is proportional to sheet complexity, not screen
 * pixels, and we key elements by ID to let the browser diff the DOM cheaply.
 *
 * Render order (mirrors the native egui renderer in src/render/sheet.rs):
 *   1. Rim border (sheet mode colour)
 *   2. Region fills (heraldic tincture patterns)
 *   3. Intra-region edges
 *   4. Nodes (circles + labels)
 *   5. Cross-region reference edges (drawn last, unclipped)
 *   6. Cut boundaries (solid oval = verso, dashed oval = recto)
 *   7. Macro panel (bottom-left overlay)
 *
 * Interaction:
 *   - Click a node or region to select it (fires "teg-select" event).
 *   - Click+drag a node to move it (updates LayoutState only; no WASM call).
 *   - Click+drag a region header to move the whole region.
 *   - Double-click a node to inline-edit its label.
 *   - Shift+mousedown on a node to draw an edge to another node.
 *   - Right-click a node or region to show the context action panel.
 */

import type { TegBridge } from "../wasm-bridge.js";
import type { RegionRecord, NodeRecord, SheetMeta } from "../loro-schema.js";
import {
  ensurePattern,
  patternFill,
  TINCTURE_FILL,
  TINCTURE_STROKE,
} from "./tinctures.js";
import { LayoutState } from "./layout.js";

// ── Constants ─────────────────────────────────────────────────────────────────

const NODE_RADIUS  = 18;
const FONT_SIZE    = 11;
const STROKE_W     = 1.5;
const RIM_WIDTH    = 5;

const RIM_COLOR: Record<string, string> = {
  assertion:    "#3c3c3c",
  interrogation:"#0050b4",
  destination:  "#007832",
};

const CUT_RECTO_DASH = "6,3";

// ── TegCanvas ─────────────────────────────────────────────────────────────────

export class TegCanvas {
  private container: HTMLElement;
  private svg:    SVGSVGElement;
  private defs:   SVGDefsElement;
  private layout: LayoutState;
  private bridge: TegBridge | null = null;

  // Interaction state
  private dragTarget: { kind: "node" | "region"; id: string; nodeIds: string[] } | null = null;
  private dragStart:  { svgX: number; svgY: number } | null = null;
  private selectedId: string | null = null;

  // Highlight / flash state
  private _highlightIds: Set<string> = new Set();
  private _flashIds: Set<string> = new Set();

  // Edge drawing state
  private edgeSrc: string | null = null;
  private ghostLine: SVGLineElement | null = null;

  // Context action panel
  private contextPanel: HTMLDivElement;

  constructor(container: HTMLElement) {
    this.container = container;
    this.layout = new LayoutState();

    this.svg  = document.createElementNS("http://www.w3.org/2000/svg", "svg") as SVGSVGElement;
    this.defs = document.createElementNS("http://www.w3.org/2000/svg", "defs") as SVGDefsElement;
    this.svg.appendChild(this.defs);
    this.svg.setAttribute("width",  "100%");
    this.svg.setAttribute("height", "100%");
    this.svg.style.display = "block";
    container.appendChild(this.svg);

    // Context action panel — fixed-position overlay on body so overflow:hidden
    // on the canvas-host does not clip it.
    this.contextPanel = document.createElement("div");
    this.contextPanel.style.cssText = [
      "position: fixed",
      "display: none",
      "background: #2a2a2a",
      "border: 1px solid #555",
      "border-radius: 5px",
      "padding: 4px",
      "z-index: 9999",
      "box-shadow: 0 2px 8px rgba(0,0,0,0.5)",
      "min-width: 140px",
    ].join(";");
    document.body.appendChild(this.contextPanel);

    // Re-layout whenever the container is resized (handles first paint + window resize).
    const ro = new ResizeObserver(() => {
      if (this.bridge) this._relayout();
    });
    ro.observe(container);

    this.attachEvents();
  }

  /** Connect the bridge and perform the initial layout + render. */
  connect(bridge: TegBridge): void {
    this.bridge = bridge;
    // ResizeObserver will fire on the next frame with real dimensions.
    // Also do an immediate render so content appears even before the observer fires.
    this._relayout();
  }

  /** Public — call after a full reload to recompute positions from scratch. */
  relayout(): void { this._relayout(); }

  // ── Highlight / flash API ─────────────────────────────────────────────────

  setHighlight(ids: string[]): void {
    this._highlightIds = new Set(ids);
    this.render();
  }

  clearHighlight(): void {
    this._highlightIds = new Set();
    this.render();
  }

  flashNodes(ids: string[]): void {
    this._flashIds = new Set(ids);
    this.render();
    setTimeout(() => {
      this._flashIds = new Set();
      this.render();
    }, 700);
  }

  // ── Layout / render ────────────────────────────────────────────────────────

  private _relayout(): void {
    if (!this.bridge) return;
    const rect = this.svg.getBoundingClientRect();
    const w = rect.width  > 10 ? rect.width  : 900;
    const h = rect.height > 10 ? rect.height : 600;
    const lay = this.bridge.computeLayout(w, h);
    this.layout.applyLayout(lay);
    this.render();
  }

  /** Full re-render from current Loro doc state. */
  render(): void {
    if (!this.bridge) return;

    // Clear everything below defs.
    while (this.svg.lastChild && this.svg.lastChild !== this.defs) {
      this.svg.removeChild(this.svg.lastChild);
    }

    const meta = this.bridge.sheet();
    if (!meta) return;

    const rootId = meta.root_region_id;
    const root   = this.bridge.region(rootId);
    if (!root) return;

    const rootBox = this.layout.regionBox(rootId);
    if (!rootBox) return;

    // 1. Rim border.
    this.renderRim(meta, rootBox);

    // 2–6. Region tree (depth-first).
    this.renderRegion(root, rootBox);

    // 7. Cross-region reference edges (after full tree, unclipped).
    this.renderRefEdges();

    // 8. Macro panel overlay.
    this.renderMacroPanel(rootBox);

    // 9. Ghost edge line (edge drawing mode).
    if (this.ghostLine) {
      this.svg.appendChild(this.ghostLine);
    }
  }

  // ── Rim ─────────────────────────────────────────────────────────────────────

  private renderRim(meta: SheetMeta, box: { x: number; y: number; w: number; h: number }): void {
    const color = RIM_COLOR[meta.mode] ?? "#555";
    const r = appendSvg<SVGRectElement>(this.svg, "rect");
    r.setAttribute("x",      String(box.x - RIM_WIDTH / 2));
    r.setAttribute("y",      String(box.y - RIM_WIDTH / 2));
    r.setAttribute("width",  String(box.w + RIM_WIDTH));
    r.setAttribute("height", String(box.h + RIM_WIDTH));
    r.setAttribute("fill",   "none");
    r.setAttribute("stroke", color);
    r.setAttribute("stroke-width", String(RIM_WIDTH));

    const label = appendSvg<SVGTextElement>(this.svg, "text");
    label.setAttribute("x", String(box.x + 4));
    label.setAttribute("y", String(box.y - 6));
    label.setAttribute("font-size", String(FONT_SIZE * 0.85));
    label.setAttribute("fill", color);
    label.setAttribute("font-family", "system-ui, sans-serif");
    label.textContent = sheetModeLabel(meta.mode);
  }

  // ── Region ───────────────────────────────────────────────────────────────────

  private renderRegion(region: RegionRecord, box: { x: number; y: number; w: number; h: number }): void {
    if (!this.bridge) return;

    // Ensure tincture pattern is in defs.
    ensurePattern(this.defs, region.tincture);

    // Fill.
    const fill = appendSvg<SVGRectElement>(this.svg, "rect");
    fill.setAttribute("id",     `teg-region-fill-${region.id}`);
    fill.setAttribute("x",      String(box.x));
    fill.setAttribute("y",      String(box.y));
    fill.setAttribute("width",  String(box.w));
    fill.setAttribute("height", String(box.h));
    fill.setAttribute("fill",   patternFill(region.tincture));
    fill.dataset["kind"] = "region";
    fill.dataset["id"]   = region.id;

    // Intra-region edges.
    for (const eid of region.edge_ids) {
      const edge = this.bridge.edge(eid);
      if (!edge) continue;
      const sp = this.layout.nodePos(edge.src);
      const tp = this.layout.nodePos(edge.tgt);
      if (!sp || !tp) continue;

      const line = appendSvg<SVGLineElement>(this.svg, "line");
      line.setAttribute("x1", String(sp.x)); line.setAttribute("y1", String(sp.y));
      line.setAttribute("x2", String(tp.x)); line.setAttribute("y2", String(tp.y));
      line.setAttribute("stroke", TINCTURE_STROKE[region.tincture]);
      line.setAttribute("stroke-width", String(STROKE_W));
      if (edge.kind === "dependency") {
        line.setAttribute("marker-end", "url(#teg-arrow)");
      }
    }

    // Nodes.
    for (const nid of region.node_ids) {
      const node = this.bridge.node(nid);
      if (!node) continue;
      const pos  = this.layout.nodePos(nid);
      if (!pos) continue;
      this.renderNode(node, pos, region);
    }

    // Recurse into children.
    for (const cid of region.child_ids) {
      const child    = this.bridge.region(cid);
      const childBox = this.layout.regionBox(cid);
      if (child && childBox) this.renderRegion(child, childBox);
    }

    // Cut boundary (drawn on top).
    if (region.cut) {
      const stroke   = TINCTURE_STROKE[region.tincture];
      const rx       = box.w / 2;
      const ry       = box.h / 2;
      const cx       = box.x + rx;
      const cy       = box.y + ry;
      const cutEl    = appendSvg<SVGEllipseElement>(this.svg, "ellipse");
      cutEl.setAttribute("cx", String(cx));
      cutEl.setAttribute("cy", String(cy));
      cutEl.setAttribute("rx", String(rx));
      cutEl.setAttribute("ry", String(ry));
      cutEl.setAttribute("fill",   "none");
      cutEl.setAttribute("stroke", stroke);
      cutEl.setAttribute("stroke-width", String(STROKE_W * 1.5));
      if (region.cut === "recto") {
        cutEl.setAttribute("stroke-dasharray", CUT_RECTO_DASH);
      }
      cutEl.dataset["kind"] = "region";
      cutEl.dataset["id"]   = region.id;
    }
  }

  // ── Node ─────────────────────────────────────────────────────────────────────

  private renderNode(node: NodeRecord, pos: NodePos, _region: RegionRecord): void {
    const isSelected  = this.selectedId === node.id;
    const isHighlight = this._highlightIds.has(node.id);
    const isFlash     = this._flashIds.has(node.id);
    const fill        = isSelected ? "#ffe066" : TINCTURE_FILL[node.tincture];
    const stroke      = TINCTURE_STROKE[node.tincture];
    const r           = node.kind === "predicate" ? NODE_RADIUS * 0.8 : NODE_RADIUS;

    // Highlight ring (drawn before the node so it appears behind).
    if (isHighlight) {
      const ring = appendSvg<SVGCircleElement>(this.svg, "circle");
      ring.setAttribute("cx", String(pos.x));
      ring.setAttribute("cy", String(pos.y));
      ring.setAttribute("r",  String(r + 8));
      ring.setAttribute("fill", "none");
      ring.setAttribute("stroke", stroke);
      ring.setAttribute("stroke-width", "2");
      ring.setAttribute("opacity", "0.5");
      ring.setAttribute("pointer-events", "none");
    }

    // Flash ring.
    if (isFlash) {
      const ring = appendSvg<SVGCircleElement>(this.svg, "circle");
      ring.setAttribute("cx", String(pos.x));
      ring.setAttribute("cy", String(pos.y));
      ring.setAttribute("r",  String(r + 8));
      ring.setAttribute("fill", "none");
      ring.setAttribute("stroke", "#ffe066");
      ring.setAttribute("stroke-width", "2");
      ring.setAttribute("pointer-events", "none");
    }

    const circle = appendSvg<SVGCircleElement>(this.svg, "circle");
    circle.setAttribute("cx", String(pos.x));
    circle.setAttribute("cy", String(pos.y));
    circle.setAttribute("r",  String(r));
    circle.setAttribute("fill",         fill);
    circle.setAttribute("stroke",       stroke);
    circle.setAttribute("stroke-width", String(STROKE_W));
    circle.dataset["kind"] = "node";
    circle.dataset["id"]   = node.id;
    if (node.kind === "action") {
      circle.setAttribute("stroke-dasharray", "4,2");
    }

    const text = appendSvg<SVGTextElement>(this.svg, "text");
    text.setAttribute("x",           String(pos.x));
    text.setAttribute("y",           String(pos.y + FONT_SIZE * 0.35));
    text.setAttribute("text-anchor", "middle");
    text.setAttribute("font-size",   String(FONT_SIZE));
    text.setAttribute("font-family", "system-ui, sans-serif");
    text.setAttribute("fill",        stroke);
    text.setAttribute("pointer-events", "none");
    text.textContent = node.label;
  }

  // ── Cross-region reference edges ─────────────────────────────────────────────

  private renderRefEdges(): void {
    if (!this.bridge) return;
    for (const id of [...this.bridge.doc.getMap("ref_edges").keys()]) {
      const re = this.bridge.refEdge(id);
      if (!re) continue;
      const sp = this.layout.nodePos(re.src);
      const tp = this.layout.nodePos(re.tgt);
      if (!sp || !tp) continue;

      const line = appendSvg<SVGLineElement>(this.svg, "line");
      line.setAttribute("x1", String(sp.x)); line.setAttribute("y1", String(sp.y));
      line.setAttribute("x2", String(tp.x)); line.setAttribute("y2", String(tp.y));
      line.setAttribute("stroke",           "#8866cc");
      line.setAttribute("stroke-width",     String(STROKE_W));
      line.setAttribute("stroke-dasharray", "8,4");
      line.setAttribute("marker-end",       "url(#teg-ref-arrow)");
      if (re.crossing === "requires_annotation") {
        line.setAttribute("stroke", "#cc6600");
      } else if (re.crossing === "invalid") {
        line.setAttribute("stroke", "#cc0000");
      }
    }
  }

  // ── Macro panel ───────────────────────────────────────────────────────────────

  private renderMacroPanel(rootBox: { x: number; y: number; w: number; h: number }): void {
    if (!this.bridge) return;
    const macroIds = this.bridge.macroIds();
    if (macroIds.length === 0) return;

    const lineH = FONT_SIZE + 6;
    const pad   = 8;
    const w     = 240;
    const h     = pad * 2 + lineH * (1 + macroIds.length);
    const ox    = rootBox.x + 10;
    const oy    = rootBox.y + rootBox.h - h - 10;

    const bg = appendSvg<SVGRectElement>(this.svg, "rect");
    bg.setAttribute("x", String(ox)); bg.setAttribute("y", String(oy));
    bg.setAttribute("width", String(w)); bg.setAttribute("height", String(h));
    bg.setAttribute("rx", "4");
    bg.setAttribute("fill", "rgba(230,230,255,0.92)");
    bg.setAttribute("stroke", "#8888cc");
    bg.setAttribute("stroke-width", "1");

    addPanelText(this.svg, ox + pad, oy + pad + FONT_SIZE * 0.85, "Macros:", "#4444aa", FONT_SIZE * 0.9);

    macroIds.forEach((mid, i) => {
      const m = this.bridge!.macro_(mid);
      if (!m) return;
      const firingTag = m.firing === "auto" ? "[auto]" : m.firing === "once" ? "[once]" : "[manual]";
      const label     = `  ${m.name}  ${firingTag}  ${m.tincture}`;
      addPanelText(this.svg, ox + pad, oy + pad + lineH * (i + 1.5), label, "#333", FONT_SIZE * 0.85);
    });
  }

  // ── Interaction ───────────────────────────────────────────────────────────────

  private attachEvents(): void {
    this.svg.addEventListener("mousedown",  (e) => this.onMouseDown(e));
    this.svg.addEventListener("mousemove",  (e) => this.onMouseMove(e));
    this.svg.addEventListener("mouseup",    (e) => this.onMouseUp(e));
    this.svg.addEventListener("mouseleave", ()  => this.onMouseLeave());
    this.svg.addEventListener("dblclick",   (e) => this.onDblClick(e));

    // Dismiss context panel when clicking outside it.
    document.addEventListener("mousedown", (e) => {
      if (!this.contextPanel.contains(e.target as Node) &&
          e.target !== this.contextPanel) {
        this._hideContextPanel();
      }
    }, { capture: true });
  }

  private svgPoint(e: MouseEvent): { svgX: number; svgY: number } {
    const rect = this.svg.getBoundingClientRect();
    return { svgX: e.clientX - rect.left, svgY: e.clientY - rect.top };
  }

  private onMouseDown(e: MouseEvent): void {
    // Edge drawing mode: Shift+mousedown on node.
    const target = e.target as SVGElement;
    const kind   = target.dataset["kind"];
    const id     = target.dataset["id"];

    if (e.shiftKey && kind === "node" && id) {
      e.preventDefault();
      this.edgeSrc = id;
      const pos = this.layout.nodePos(id);
      if (pos) {
        this.ghostLine = document.createElementNS("http://www.w3.org/2000/svg", "line") as SVGLineElement;
        this.ghostLine.setAttribute("x1", String(pos.x));
        this.ghostLine.setAttribute("y1", String(pos.y));
        this.ghostLine.setAttribute("x2", String(pos.x));
        this.ghostLine.setAttribute("y2", String(pos.y));
        this.ghostLine.setAttribute("stroke", "#88aaff");
        this.ghostLine.setAttribute("stroke-width", "1.5");
        this.ghostLine.setAttribute("stroke-dasharray", "6,3");
        this.ghostLine.setAttribute("pointer-events", "none");
        this.svg.appendChild(this.ghostLine);
      }
      return;
    }

    if (!kind || !id) {
      this._hideContextPanel();
      return;
    }

    this.selectedId = id;
    this.dragStart  = this.svgPoint(e);

    if (kind === "node") {
      this.dragTarget = { kind: "node", id, nodeIds: [] };
    } else if (kind === "region") {
      const region = this.bridge?.region(id);
      this.dragTarget = { kind: "region", id, nodeIds: region?.node_ids ?? [] };
    }

    // Show context panel below-right of click point.
    this._showContextPanel(e, kind as "node" | "region", id);

    this.fireTegSelect(kind, id);
    this.render();
  }

  private onMouseMove(e: MouseEvent): void {
    // Update ghost line if in edge drawing mode.
    if (this.edgeSrc && this.ghostLine) {
      const pt = this.svgPoint(e);
      this.ghostLine.setAttribute("x2", String(pt.svgX));
      this.ghostLine.setAttribute("y2", String(pt.svgY));
      return;
    }

    if (!this.dragTarget || !this.dragStart) return;
    const cur = this.svgPoint(e);
    const dx  = cur.svgX - this.dragStart.svgX;
    const dy  = cur.svgY - this.dragStart.svgY;

    if (this.dragTarget.kind === "node") {
      this.layout.dragNode(this.dragTarget.id, dx, dy);
    } else {
      this.layout.dragRegion(this.dragTarget.id, this.dragTarget.nodeIds, dx, dy);
    }

    this.dragStart = cur;
    this._hideContextPanel();
    this.render();
  }

  private onMouseUp(e: MouseEvent): void {
    // Edge drawing: complete or cancel.
    if (this.edgeSrc) {
      const target = e.target as SVGElement;
      const kind   = target.dataset["kind"];
      const tgtId  = target.dataset["id"];
      if (kind === "node" && tgtId && tgtId !== this.edgeSrc) {
        this.svg.dispatchEvent(
          new CustomEvent("teg-connect", {
            detail:   { src: this.edgeSrc, tgt: tgtId },
            bubbles:  true,
            composed: true,
          })
        );
      }
      this._cancelEdgeDrawing();
      return;
    }

    this.dragTarget = null;
    this.dragStart  = null;
  }

  private onMouseLeave(): void {
    if (this.edgeSrc) {
      this._cancelEdgeDrawing();
      return;
    }
    this.dragTarget = null;
    this.dragStart  = null;
  }

  private _cancelEdgeDrawing(): void {
    this.edgeSrc = null;
    if (this.ghostLine && this.ghostLine.parentNode) {
      this.ghostLine.parentNode.removeChild(this.ghostLine);
    }
    this.ghostLine = null;
  }

  private onDblClick(e: MouseEvent): void {
    const target = e.target as SVGElement;
    const kind   = target.dataset["kind"];
    const id     = target.dataset["id"];
    if (kind === "node" && id) {
      this._startInlineEdit(id);
    }
  }

  // ── Inline label editing ──────────────────────────────────────────────────

  private _startInlineEdit(nodeId: string): void {
    if (!this.bridge) return;
    const node = this.bridge.node(nodeId);
    const pos  = this.layout.nodePos(nodeId);
    if (!node || !pos) return;

    const svgRect = this.svg.getBoundingClientRect();
    const contRect = this.container.getBoundingClientRect();
    const inputW = 100;
    const inputH = 22;

    // Position input centered on node, relative to container.
    const left = (svgRect.left - contRect.left) + pos.x - inputW / 2;
    const top  = (svgRect.top  - contRect.top)  + pos.y - inputH / 2;

    const input = document.createElement("input");
    input.type  = "text";
    input.value = node.label;
    input.style.cssText = [
      "position: absolute",
      `left: ${left}px`,
      `top: ${top}px`,
      `width: ${inputW}px`,
      `height: ${inputH}px`,
      "background: #222",
      "color: #eee",
      "border: 1px solid #88aaff",
      "border-radius: 3px",
      "padding: 2px 6px",
      "font-family: system-ui, sans-serif",
      "font-size: 12px",
      "text-align: center",
      "outline: none",
      "z-index: 200",
    ].join(";");

    this.container.appendChild(input);
    input.focus();
    input.select();

    const commit = () => {
      const newLabel = input.value.trim();
      if (newLabel !== node.label && this.bridge) {
        const nodesMap = this.bridge.doc.getMap("nodes");
        const raw = nodesMap.get(nodeId) as string | undefined;
        if (raw) {
          try {
            const rec = JSON.parse(raw);
            rec.label = newLabel;
            nodesMap.set(nodeId, JSON.stringify(rec));
            (this.bridge.doc as any).commit?.();
          } catch {
            // ignore parse errors
          }
        }
      }
      cleanup();
    };

    const cancel = () => cleanup();

    const cleanup = () => {
      if (input.parentNode) input.parentNode.removeChild(input);
      this.render();
    };

    input.addEventListener("keydown", (ev) => {
      if (ev.key === "Enter") { ev.preventDefault(); commit(); }
      else if (ev.key === "Escape") { ev.preventDefault(); cancel(); }
    });
    input.addEventListener("blur", commit);
  }

  // ── Context action panel ──────────────────────────────────────────────────

  private _showContextPanel(e: MouseEvent, kind: "node" | "region", id: string): void {
    this.contextPanel.innerHTML = "";

    const actions: Array<{ label: string; action: () => void }> = [];

    if (kind === "node") {
      actions.push({
        label: "Erase node",
        action: () => {
          const node = this.bridge?.node(id);
          if (node) {
            this._fireRequest({ kind: "erase", node_id: node.id, region_id: node.region_id });
          }
          this._hideContextPanel();
        },
      });
      actions.push({
        label: "Rename…",
        action: () => {
          this._hideContextPanel();
          this._startInlineEdit(id);
        },
      });
    } else if (kind === "region") {
      actions.push({
        label: "Add double cut",
        action: () => {
          this._fireRequest({ kind: "add_double_cut", region_id: id });
          this._hideContextPanel();
        },
      });
      actions.push({
        label: "Remove double cut",
        action: () => {
          this._fireRequest({ kind: "remove_double_cut", region_id: id });
          this._hideContextPanel();
        },
      });
    }

    for (const a of actions) {
      const btn = document.createElement("button");
      btn.textContent = a.label;
      btn.style.cssText = [
        "display: block",
        "width: 100%",
        "background: #333",
        "color: #ccc",
        "border: 1px solid #555",
        "border-radius: 3px",
        "padding: 4px 8px",
        "margin-bottom: 2px",
        "cursor: pointer",
        "font-size: 11px",
        "text-align: left",
        "font-family: system-ui, sans-serif",
      ].join(";");
      btn.addEventListener("mouseenter", () => { btn.style.background = "#444"; });
      btn.addEventListener("mouseleave", () => { btn.style.background = "#333"; });
      btn.addEventListener("mousedown", (ev) => { ev.stopPropagation(); });
      btn.addEventListener("click", a.action);
      this.contextPanel.appendChild(btn);
    }

    // Position below-right of the click point using fixed viewport coords.
    this.contextPanel.style.left    = `${e.clientX + 6}px`;
    this.contextPanel.style.top     = `${e.clientY + 6}px`;
    this.contextPanel.style.display = "block";
  }

  private _hideContextPanel(): void {
    this.contextPanel.style.display = "none";
  }

  private _fireRequest(req: Record<string, unknown>): void {
    this.svg.dispatchEvent(
      new CustomEvent("teg-request", {
        detail:   req,
        bubbles:  true,
        composed: true,
      })
    );
  }

  private fireTegSelect(kind: string, id: string): void {
    this.svg.dispatchEvent(
      new CustomEvent("teg-select", {
        detail:   { kind, id },
        bubbles:  true,
        composed: true,
      })
    );
  }
}

// ── SVG helpers ───────────────────────────────────────────────────────────────

type NodePos = { x: number; y: number };

function appendSvg<T extends SVGElement>(parent: SVGElement, tag: string): T {
  const el = document.createElementNS("http://www.w3.org/2000/svg", tag) as T;
  parent.appendChild(el);
  return el;
}

function addPanelText(
  svg: SVGSVGElement,
  x: number, y: number,
  text: string,
  fill: string,
  size: number,
): void {
  const el = appendSvg<SVGTextElement>(svg, "text");
  el.setAttribute("x",           String(x));
  el.setAttribute("y",           String(y));
  el.setAttribute("font-size",   String(size));
  el.setAttribute("font-family", "monospace");
  el.setAttribute("fill",        fill);
  el.textContent = text;
}

function sheetModeLabel(mode: string): string {
  switch (mode) {
    case "assertion":    return "Sheet of Assertion";
    case "interrogation": return "Sheet of Interrogation";
    case "destination":  return "Sheet of Destination";
    default:             return mode;
  }
}
