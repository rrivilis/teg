/**
 * Client-side layout state.
 *
 * The initial layout is provided by `WasmEngine.auto_layout()` (Rust, via WASM).
 * After that, the JS canvas owns positions: users drag nodes and regions freely
 * without triggering a re-layout from Rust.
 *
 * This module holds the mutable position state for the current session and
 * handles drag interactions.
 */

import type { JsLayout } from "../loro-schema.js";

export interface RegionBox { x: number; y: number; w: number; h: number; }
export interface NodePos   { x: number; y: number; }

export class LayoutState {
  private regions = new Map<string, RegionBox>();
  private nodes   = new Map<string, NodePos>();

  /** Replace all positions from a fresh auto-layout (e.g., after reload). */
  applyLayout(layout: JsLayout): void {
    this.regions.clear();
    this.nodes.clear();
    for (const [id, b] of Object.entries(layout.regions)) {
      this.regions.set(id, { ...b });
    }
    for (const [id, p] of Object.entries(layout.nodes)) {
      this.nodes.set(id, { ...p });
    }
  }

  regionBox(id: string): RegionBox | undefined { return this.regions.get(id); }
  nodePos(id: string):   NodePos   | undefined { return this.nodes.get(id);   }

  setNodePos(id: string, pos: NodePos):     void { this.nodes.set(id, pos);   }
  setRegionBox(id: string, box: RegionBox): void { this.regions.set(id, box); }

  /** Move a node by delta, clamped to the canvas bounds. */
  dragNode(id: string, dx: number, dy: number): void {
    const p = this.nodes.get(id);
    if (p) this.nodes.set(id, { x: p.x + dx, y: p.y + dy });
  }

  /** Move a region (and all its nodes) by delta. */
  dragRegion(regionId: string, nodeIds: string[], dx: number, dy: number): void {
    const b = this.regions.get(regionId);
    if (b) this.regions.set(regionId, { x: b.x + dx, y: b.y + dy, w: b.w, h: b.h });
    for (const nid of nodeIds) {
      this.dragNode(nid, dx, dy);
    }
  }
}
