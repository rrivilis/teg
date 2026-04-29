/**
 * TEG-Lang Loro Document Schema  —  v0.1  (Phase 1)
 *
 * THIS FILE IS A DESIGN ARTIFACT.
 *
 * It specifies the exact structure of the Loro document that backs the
 * TEG-Lang web editor. Every container name, every key format, every
 * discriminant string, and every record shape is defined here and nowhere
 * else. The Rust `wasm_schema.rs` and the JS `wasm-bridge.ts` are both
 * derived from this specification.
 *
 * ─────────────────────────────────────────────────────────────────────────────
 * DOCUMENT LAYOUT
 * ─────────────────────────────────────────────────────────────────────────────
 *
 * The Loro document holds seven named containers:
 *
 *   doc.getMap("sheet")      → SheetMeta stored under key "meta"
 *   doc.getMap("regions")    → RegionRecord per region, keyed by hex ID
 *   doc.getMap("nodes")      → NodeRecord per node, keyed by hex ID
 *   doc.getMap("edges")      → EdgeRecord per intra-region edge, keyed by hex ID
 *   doc.getMap("ref_edges")  → RefEdgeRecord per cross-region edge, keyed by hex ID
 *   doc.getMap("macros")     → MacroRecord per macro, keyed by hex ID
 *   doc.getList("log")       → LogEntry[], append-only, each item JSON-encoded
 *
 * ─────────────────────────────────────────────────────────────────────────────
 * ID FORMAT
 * ─────────────────────────────────────────────────────────────────────────────
 *
 * All IDs are zero-padded 16-character lowercase hex strings encoding the
 * underlying u64 counter value from the Rust engine. Example:
 *
 *   NodeId(7)    → "0000000000000007"
 *   RegionId(42) → "000000000000002a"
 *
 * This format is:
 *   • Stable across WASM/JS boundary (no BigInt required)
 *   • Lexicographically sortable in insertion order
 *   • Human-readable in browser devtools
 *
 * ─────────────────────────────────────────────────────────────────────────────
 * STATE vs. HISTORY
 * ─────────────────────────────────────────────────────────────────────────────
 *
 * The five state containers (regions, nodes, edges, ref_edges, macros) are
 * *replaced wholesale* on every snapshot application. They always reflect the
 * current, live state of the Phemic sheet.
 *
 * The `log` container is *append-only*. The JS side tracks a `logOffset`
 * counter and only appends entries from that offset onward. The full log is
 * the canonical history of the dialogue between Graphist and Interpreter.
 *
 * Loro's internal CRDT op log handles merge resolution for concurrent edits.
 * The semantic `log` container is the human-readable record of what happened
 * at the TEG-Lang level — permissions applied, macros fired, observations made.
 *
 * ─────────────────────────────────────────────────────────────────────────────
 * COLLABORATION MODEL (Phase 2)
 * ─────────────────────────────────────────────────────────────────────────────
 *
 * In Phase 1, the Rust engine is the sole source of truth and the Loro doc is
 * a sync/history substrate. In Phase 2, two collaborators can hold independent
 * Loro docs, exchange encoded ops via `doc.export(ExportMode.Updates)`, and
 * merge them with `doc.import(...)`. The semantic log will then contain
 * interleaved entries from both parties, resolvable by Loro's version vectors.
 *
 * Time-travel: `doc.checkout(frontiers)` restores any prior sheet state.
 * The log entries between two checkpoints describe the full derivation path.
 */

// ─────────────────────────────────────────────────────────────────────────────
// Primitive string literals (exhaustive unions)
// ─────────────────────────────────────────────────────────────────────────────

/** All ten heraldic tinctures. */
export type TinctureStr =
  | "argent" | "or"                                         // Metals
  | "azure"  | "sable" | "gules" | "purpure" | "vert"      // Colors
  | "vair"   | "potent_counter_potent" | "ermine";          // Furs

/** Ontological class of a tincture. */
export type TinctureClass = "metal" | "color" | "fur";

/** The three sheet modes (illocutionary force of the whole surface). */
export type SheetMode = "assertion" | "interrogation" | "destination";

/** Cut type: which face of the Phemic sheet is exposed. */
export type CutKind = "recto" | "verso";

/** Node kind, independent of tincture context. */
export type NodeKind = "value" | "predicate" | "action" | "modal";

/** Intra-region edge kind. */
export type EdgeKind = "identity" | "dependency";

/** Validity of a cross-region reference edge. */
export type CrossingValidity =
  | "intra_region"        // same tincture class — not actually a reference edge
  | "valid"               // canonical upward crossing (Metal→Color or Color→Fur)
  | "requires_annotation" // skip-level crossing (Metal→Fur), allowed with annotation
  | "invalid";            // downward crossing — type error

/** Macro firing strength, derived from tincture class. */
export type MacroFiring = "auto" | "manual" | "once";

// ─────────────────────────────────────────────────────────────────────────────
// State records
// ─────────────────────────────────────────────────────────────────────────────

/**
 * Sheet-level metadata. Stored as a JSON string under key `"meta"` in the
 * `sheet` LoroMap. Changes only on parse/reload; never during inference.
 */
export interface SheetMeta {
  /** Illocutionary force of the whole Phemic sheet. */
  mode: SheetMode;
  /** Hex ID of the root region (the blank Phemic surface itself). */
  root_region_id: string;
}

/**
 * One region in the region tree. Stored as a JSON string in `regions`,
 * keyed by the region's hex ID.
 *
 * The region tree is reconstructed by following `parent_id` and `child_ids`
 * links. The root region has `parent_id: null` and `cut: null`.
 */
export interface RegionRecord {
  id: string;
  /** null for the root; hex ID of the enclosing region for every cut-region. */
  parent_id: string | null;
  tincture: TinctureStr;
  tincture_class: TinctureClass;
  /** null for the root region; cut kind for every other region. */
  cut: CutKind | null;
  /** Ordered node hex IDs directly inscribed in this region. */
  node_ids: string[];
  /** Ordered child region hex IDs introduced by cuts within this region. */
  child_ids: string[];
  /** Ordered intra-region edge hex IDs. */
  edge_ids: string[];
  /**
   * How many cuts this region is nested inside (root = 0).
   * Even depth → evenly enclosed (erasure permitted).
   * Odd depth  → oddly enclosed (insertion permitted).
   */
  nesting_depth: number;
}

/**
 * One node. Stored as a JSON string in `nodes`, keyed by the node's hex ID.
 *
 * Tincture is inherited from the containing region and is stored here for
 * convenience so the canvas does not need to resolve the region for every
 * node render. It is always consistent with `regions[region_id].tincture`.
 */
export interface NodeRecord {
  id: string;
  region_id: string;
  label: string;
  kind: NodeKind;
  tincture: TinctureStr;
  tincture_class: TinctureClass;
}

/**
 * One intra-region edge. Stored as a JSON string in `edges`, keyed by the
 * edge's hex ID.
 *
 * Both `src` and `tgt` are node hex IDs within the same region (or the
 * same tincture class). Cross-tincture edges are `RefEdgeRecord`s.
 */
export interface EdgeRecord {
  id: string;
  kind: EdgeKind;
  src: string;
  tgt: string;
  region_id: string;
}

/**
 * One cross-region reference edge. Stored as a JSON string in `ref_edges`.
 *
 * In Peirce's terminology: a line of identity crossing a cut boundary,
 * relating subjects of *different categories of being*. Not a coercion —
 * a primitive edge whose semantics depend on the tincture pair it bridges.
 */
export interface RefEdgeRecord {
  id: string;
  src: string;
  src_tincture: TinctureStr;
  tgt: string;
  tgt_tincture: TinctureStr;
  crossing: CrossingValidity;
}

/** Serialised form of a pattern atom (a node slot in a SubgraphPattern). */
export interface PatternAtomSer {
  /** "var" = wildcard binding; "literal" = exact match. */
  kind: "var" | "literal";
  /** Variable name. Present only when kind == "var". */
  name?: string;
  /** Node kind to match. Present only when kind == "literal". */
  node_kind?: NodeKind;
  /** Label to match exactly. Present only when kind == "literal". */
  label?: string;
}

/** One node slot in a SubgraphPattern. */
export interface PatternNodeSer {
  /** 0-based index within this pattern. Used by PatternEdgeSer endpoints. */
  index: number;
  atom: PatternAtomSer;
}

/** One edge in a SubgraphPattern. */
export interface PatternEdgeSer {
  src_idx: number;
  tgt_idx: number;
  /** true = Dependency (directed); false = Identity (undirected). */
  directed: boolean;
}

/** Serialised SubgraphPattern (LHS or RHS of a MacroRecord). */
export interface PatternSer {
  nodes: PatternNodeSer[];
  edges: PatternEdgeSer[];
}

/**
 * One macro definition inscribed on the Phemic sheet. Stored as a JSON
 * string in `macros`, keyed by the macro's hex ID.
 *
 * Macros are first-class graph citizens: they appear in the dialogue log,
 * carry a tincture that governs firing strength, and can in principle be
 * subject to the four inference permissions.
 *
 * Firing semantics by tincture class:
 *   - Fur  (auto)   — fires on every fixpoint pass; a necessary rule
 *   - Color (manual) — requires explicit `ApplyMacro` request; a possible rewrite
 *   - Metal (once)  — fires once on first match, then ceases; a deterministic fact
 */
export interface MacroRecord {
  id: string;
  name: string;
  tincture: TinctureStr;
  tincture_class: TinctureClass;
  firing: MacroFiring;
  lhs: PatternSer;
  rhs: PatternSer;
}

// ─────────────────────────────────────────────────────────────────────────────
// Dialogue log entries
// ─────────────────────────────────────────────────────────────────────────────

/**
 * All permission kinds. Maps 1:1 to `PermissionKind` in Rust.
 * Used in `PermissionApplied` and `PermissionDenied` log entries.
 */
export type PermissionKindStr =
  | "erasure" | "insertion" | "iteration" | "de_iteration"
  | "add_double_cut" | "remove_double_cut"
  | "apply_rule" | "modal_affirmation" | "macro_application";

/** All structural observation kinds. Maps 1:1 to `ObservationKind` in Rust. */
export type ObservationKindStr =
  | "mixed_verso_recto"   // verso_cut { recto_cut { G } } — possible that not-G
  | "mixed_recto_verso"   // recto_cut { verso_cut { G } } — necessarily G
  | "stranded_necessity"; // fur region with no color-class ref edges

/**
 * One entry in the dialogue log LoroList.
 *
 * The `kind` field is the discriminant. This is a tagged union; each variant
 * carries only the fields relevant to that event. Maps 1:1 to `DialogueEntry`
 * in Rust.
 *
 * The log is the proof. A complete `LogEntry[]` is a faithful, verifiable
 * record of every event on the Phemic sheet from construction to the present
 * moment. The sheet state at any point is fully determined by replaying the
 * log from the beginning.
 */
export type LogEntry =
  | { kind: "inscription";        node_id: string; region_id: string; tincture: TinctureStr }
  | { kind: "region_added";       region_id: string; parent_id: string; tincture: TinctureStr; cut: CutKind }
  | { kind: "reference_edge_added"; src_node: string; src_tincture: TinctureStr; tgt_node: string; tgt_tincture: TinctureStr }
  | { kind: "macro_inscribed";    macro_id: string; name: string; tincture: TinctureStr }
  | { kind: "macro_fired";        macro_id: string; name: string; region_id: string; nodes_removed: number; nodes_inserted: number }
  | { kind: "permission_applied"; permission: PermissionKindStr; region_id: string; tincture: TinctureStr }
  | { kind: "permission_denied";  permission: PermissionKindStr; reason: string }
  | { kind: "fixpoint";           auto_eliminations: number; manual_processed: number; mixed_mode_double_cuts: number }
  | { kind: "observation";        observation: ObservationKindStr; region_id: string }
  | { kind: "inference_fired";    rule_name: string; region_ids: string[] }
  | { kind: "modal_affirmation";  outer_region: string; tincture: TinctureStr; node_id: string };

// ─────────────────────────────────────────────────────────────────────────────
// Top-level snapshot (returned by every WASM mutating method)
// ─────────────────────────────────────────────────────────────────────────────

/**
 * Complete serialised state of the engine at a point in time.
 *
 * Returned by `WasmEngine.snapshot()`, `run_fixpoint()`, and `apply_request()`.
 * The JS bridge applies it to the Loro document inside a single transaction.
 */
export interface SheetSnapshot {
  sheet:     SheetMeta;
  regions:   Record<string, RegionRecord>;
  nodes:     Record<string, NodeRecord>;
  edges:     Record<string, EdgeRecord>;
  ref_edges: Record<string, RefEdgeRecord>;
  macros:    Record<string, MacroRecord>;
  /** Full log since engine creation. Apply only entries from `logOffset` onward. */
  log: LogEntry[];
}

/** Layout positions returned by `WasmEngine.auto_layout()`. */
export interface JsLayout {
  regions: Record<string, { x: number; y: number; w: number; h: number }>;
  nodes:   Record<string, { x: number; y: number }>;
}

// ─────────────────────────────────────────────────────────────────────────────
// Permission request (sent from JS to WASM via apply_request)
// ─────────────────────────────────────────────────────────────────────────────

/**
 * All interpreter permission requests that can be sent from the web UI.
 * Serialised to JSON and passed to `WasmEngine.apply_request(json)`.
 *
 * The `kind` field is the discriminant, matching the `PermissionRequestJs`
 * enum in `teg-wasm/src/lib.rs`.
 */
export type PermissionRequest =
  | { kind: "erase";            node_id: string; region_id: string }
  | { kind: "insert";           node_id: string; region_id: string }
  | { kind: "iterate";          node_id: string; src_region: string; dst_region: string }
  | { kind: "de_iterate";       node_id: string; src_region: string; dst_region: string }
  | { kind: "add_double_cut";   region_id: string }
  | { kind: "remove_double_cut"; region_id: string }
  | { kind: "apply_macro";      macro_id: string; region_id: string };
