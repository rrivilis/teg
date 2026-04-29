/**
 * WASM bridge and Loro document manager.
 *
 * Responsibilities:
 *  1. Load the compiled `teg-wasm` WASM module (once, lazily).
 *  2. Own the `LoroDoc` and apply `SheetSnapshot`s to it inside transactions.
 *  3. Expose a reactive `TegBridge` class that the Lit elements subscribe to.
 *
 * Architecture:
 *
 *   WasmEngine (Rust, in WASM)
 *       │  returns SheetSnapshot on every mutating call
 *       ▼
 *   TegBridge (this file)
 *       │  applies snapshot → LoroDoc in one transact()
 *       │  fires "teg-update" CustomEvent (composed: true)
 *       ▼
 *   LoroDoc  ─────────────────────────────────────────────────────┐
 *       │  doc.subscribe(...)                                      │
 *       ▼                                                          │
 *   SVG canvas (canvas.ts) ← teg-app.ts ← teg-inspector.ts etc.  │
 *                                                                  │
 *   doc.checkout(version) ──────────────────────────────────────┘
 *   (time-travel: any prior sheet state accessible via Loro history)
 */

import { LoroDoc, type LoroMap, type LoroList } from "loro-crdt";
import type {
  SheetSnapshot,
  SheetMeta,
  RegionRecord,
  NodeRecord,
  EdgeRecord,
  RefEdgeRecord,
  MacroRecord,
  LogEntry,
  JsLayout,
  PermissionRequest,
} from "./loro-schema.js";

// ── WASM module loading ───────────────────────────────────────────────────────

// The wasm-pack --target web output. Built by `npm run wasm` into web/wasm-pkg/.
// Path is relative to this file (web/src/), so one level up to web/, then wasm-pkg/.
let wasmModule: typeof import("../wasm-pkg/teg_wasm.js") | null = null;

async function loadWasm() {
  if (wasmModule) return wasmModule;
  // Dynamic import so the WASM binary is only fetched when first needed.
  const mod = await import("../wasm-pkg/teg_wasm.js");
  await mod.default(); // wasm-pack init() — fetches and compiles the .wasm binary
  wasmModule = mod;
  return mod;
}

// ── WasmEngine proxy type ─────────────────────────────────────────────────────

// We can't import the Rust type directly; declare the JS-visible shape.
interface WasmEngineHandle {
  snapshot(): SheetSnapshot;
  run_fixpoint(): SheetSnapshot;
  apply_request(json: string): SheetSnapshot;
  auto_layout(w: number, h: number): JsLayout;
  log_len(): number;
  free(): void; // wasm-bindgen drop
}

// ── Custom event ──────────────────────────────────────────────────────────────

export type TegUpdatePayload = {
  doc:      LoroDoc;
  snapshot: SheetSnapshot;
  layout:   JsLayout | null;
};

/** Fired on `window` (composed: true) whenever the Loro doc changes. */
export function fireTegUpdate(payload: TegUpdatePayload): void {
  window.dispatchEvent(
    new CustomEvent<TegUpdatePayload>("teg-update", {
      detail:   payload,
      bubbles:  true,
      composed: true,
    })
  );
}

// ── TegBridge ─────────────────────────────────────────────────────────────────

/**
 * Singleton bridge between the WASM engine and the Loro document.
 *
 * Usage:
 * ```ts
 * const bridge = await TegBridge.create(source);
 * bridge.runFixpoint();
 * bridge.applyRequest({ kind: "erase", node_id: "...", region_id: "..." });
 * ```
 *
 * Every mutating call applies the returned snapshot to the Loro doc and
 * fires a `teg-update` event so all subscribed elements re-render.
 */
export class TegBridge {
  readonly doc: LoroDoc;
  private engine: WasmEngineHandle;
  private _logOffset = 0;
  private _layout: JsLayout | null = null;

  private constructor(engine: WasmEngineHandle, doc: LoroDoc) {
    this.engine = engine;
    this.doc    = doc;
  }

  /** Parse `.teg` source and produce an initialised bridge. */
  static async create(source: string): Promise<TegBridge> {
    const mod     = await loadWasm();
    const engine  = new mod.WasmEngine(source) as unknown as WasmEngineHandle;
    const doc     = new LoroDoc();
    const bridge  = new TegBridge(engine, doc);

    const snap   = engine.snapshot();
    bridge.applySnapshot(snap);

    return bridge;
  }

  /** Re-parse source and replace the engine + Loro doc. */
  async reload(source: string): Promise<void> {
    const mod    = await loadWasm();
    this.engine.free();
    this.engine     = new mod.WasmEngine(source) as unknown as WasmEngineHandle;
    this._logOffset = 0;
    this._layout    = null;

    const snap = this.engine.snapshot();
    this.resetDoc();
    this.applySnapshot(snap);
  }

  /** Run the engine to fixpoint and sync the Loro doc. */
  runFixpoint(): void {
    const snap = this.engine.run_fixpoint();
    this.applySnapshot(snap);
  }

  /** Apply an interpreter permission request and sync the Loro doc. */
  applyRequest(req: PermissionRequest): void {
    const snap = this.engine.apply_request(JSON.stringify(req));
    this.applySnapshot(snap);
  }

  /** Recompute auto-layout for the given canvas size. */
  computeLayout(canvasW: number, canvasH: number): JsLayout {
    this._layout = this.engine.auto_layout(canvasW, canvasH);
    return this._layout;
  }

  get currentLayout(): JsLayout | null {
    return this._layout;
  }

  // ── Loro doc access helpers ─────────────────────────────────────────────────

  sheet():    SheetMeta        | null { return getJson(this.doc.getMap("sheet"),    "meta"); }
  region(id: string): RegionRecord   | null { return getJson(this.doc.getMap("regions"),  id); }
  node(id: string):   NodeRecord     | null { return getJson(this.doc.getMap("nodes"),    id); }
  edge(id: string):   EdgeRecord     | null { return getJson(this.doc.getMap("edges"),    id); }
  refEdge(id: string): RefEdgeRecord | null { return getJson(this.doc.getMap("ref_edges"), id); }
  macro_(id: string): MacroRecord    | null { return getJson(this.doc.getMap("macros"),   id); }

  /** All region IDs currently in the doc. */
  regionIds(): string[] { return [...this.doc.getMap("regions").keys()]; }
  nodeIds():   string[] { return [...this.doc.getMap("nodes").keys()]; }
  macroIds():  string[] { return [...this.doc.getMap("macros").keys()]; }

  /** All log entries currently applied. */
  log(): LogEntry[] {
    const list = this.doc.getList("log");
    const entries: LogEntry[] = [];
    for (let i = 0; i < list.length; i++) {
      const raw = list.get(i) as string | undefined;
      if (raw) {
        try { entries.push(JSON.parse(raw) as LogEntry); } catch { /* skip */ }
      }
    }
    return entries;
  }

  // ── Internal ─────────────────────────────────────────────────────────────────

  /**
   * Apply a full `SheetSnapshot` to the Loro doc inside a single transaction.
   * All subscribed components receive exactly one change notification.
   */
  private applySnapshot(snap: SheetSnapshot): void {
    // Loro batches all changes between commit() calls into one operation.
    setJson(this.doc.getMap("sheet"),    "meta",        snap.sheet);
    replaceMap(this.doc.getMap("regions"),  snap.regions);
    replaceMap(this.doc.getMap("nodes"),    snap.nodes);
    replaceMap(this.doc.getMap("edges"),    snap.edges);
    replaceMap(this.doc.getMap("ref_edges"), snap.ref_edges);
    replaceMap(this.doc.getMap("macros"),   snap.macros);
    appendLog(this.doc.getList("log"), snap.log, this._logOffset);
    this.doc.commit();

    this._logOffset = snap.log.length;
    fireTegUpdate({ doc: this.doc, snapshot: snap, layout: this._layout });
  }

  /** Clear all state containers (used before a full reload). */
  private resetDoc(): void {
    for (const name of ["sheet", "regions", "nodes", "edges", "ref_edges", "macros"]) {
      clearMap(this.doc.getMap(name));
    }
    // Do NOT clear the log — it is append-only and accumulates history.
    this.doc.commit();
  }
}

// ── LoroDoc helpers ───────────────────────────────────────────────────────────

function setJson(map: LoroMap, key: string, value: unknown): void {
  map.set(key, JSON.stringify(value));
}

function getJson<T>(map: LoroMap, key: string): T | null {
  const raw = map.get(key) as string | undefined;
  if (!raw) return null;
  try { return JSON.parse(raw) as T; } catch { return null; }
}

/** Replace all entries in a LoroMap with the given Record. */
function replaceMap(map: LoroMap, record: Record<string, unknown>): void {
  clearMap(map);
  for (const [k, v] of Object.entries(record)) {
    map.set(k, JSON.stringify(v));
  }
}

function clearMap(map: LoroMap): void {
  for (const key of [...map.keys()]) {
    map.delete(key);
  }
}

/**
 * Append log entries from `offset` onward.
 * Entries already applied (index < offset) are skipped — never duplicated.
 */
function appendLog(list: LoroList, entries: LogEntry[], offset: number): void {
  for (let i = offset; i < entries.length; i++) {
    list.insert(list.length, JSON.stringify(entries[i]));
  }
}
