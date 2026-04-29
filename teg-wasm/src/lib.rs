/// TEG-Lang WASM bridge.
///
/// Exports a single `WasmEngine` class to JavaScript. Every method that
/// modifies engine state returns a `SheetSnapshot` as a plain JSON-compatible
/// `JsValue` (via `serde-wasm-bindgen`). The JS side deserialises it and
/// applies the contained records to the Loro document inside a transaction.
///
/// ## Lifecycle
///
/// ```js
/// const engine = WasmEngine.from_source(src);        // parse .teg source
/// const snap   = engine.snapshot();                  // get initial state
/// applySnapshot(loroDoc, snap);                      // populate Loro doc
///
/// const snap2  = engine.run_fixpoint();              // transform sheet
/// applySnapshot(loroDoc, snap2);                     // sync Loro doc
/// ```
///
/// ## Error handling
///
/// `from_source` returns `Result<WasmEngine, JsValue>` — the error is a
/// plain JS string that the UI can display directly.
///
/// All other methods are infallible from the JS perspective (they do not
/// throw). If an `apply_request` call is given a request that the engine
/// rejects (e.g., a Denied permission), the returned snapshot will contain
/// a `PermissionDenied` log entry but the sheet state will be unchanged.
use wasm_bindgen::prelude::*;

use teg_lang::{
    dialogue::engine::{PermissionRequest, PropagationEngine},
    wasm_schema::SheetSnapshot,
};

/// Serialize a value to a plain JS object (maps → `{}`, not JS `Map`).
/// serde-wasm-bindgen v0.6 defaults to `Map`; this overrides that.
fn to_js<T: serde::Serialize>(v: &T) -> JsValue {
    let ser = serde_wasm_bindgen::Serializer::new().serialize_maps_as_objects(true);
    v.serialize(&ser).unwrap_or(JsValue::NULL)
}

// ── WasmEngine ────────────────────────────────────────────────────────────────

/// Opaque handle to a running TEG-Lang engine.
///
/// Constructed from parsed `.teg` source. All mutation methods return a
/// fresh `SheetSnapshot` that the caller applies to the Loro document.
#[wasm_bindgen]
pub struct WasmEngine {
    engine: PropagationEngine,
}

#[wasm_bindgen]
impl WasmEngine {
    /// Parse `.teg` source text and construct an engine ready for use.
    ///
    /// Throws a JS string on parse/lex/lower error.
    #[wasm_bindgen(constructor)]
    pub fn from_source(src: &str) -> Result<WasmEngine, JsValue> {
        teg_lang::parser::parse(src)
            .map(|engine| WasmEngine { engine })
            .map_err(|e| JsValue::from_str(&e.to_string()))
    }

    /// Return the complete current state as a `SheetSnapshot`.
    ///
    /// Cheap — no mutation; call whenever a fresh view of state is needed
    /// (e.g., immediately after construction to populate the Loro doc).
    pub fn snapshot(&self) -> JsValue {
        let snap = SheetSnapshot::from_engine(&self.engine);
        to_js(&snap)
    }

    /// Run the engine to fixpoint and return the updated snapshot.
    ///
    /// Fires all Fur-class macro rules and all auto-applicable inference
    /// permissions repeatedly until the sheet stabilises. The returned
    /// snapshot reflects the post-fixpoint state, with all fired rules
    /// recorded in the `log` field.
    pub fn run_fixpoint(&mut self) -> JsValue {
        self.engine.run_to_fixpoint();
        self.snapshot()
    }

    /// Apply a named interpreter permission request.
    ///
    /// `request_json` must be a JSON object with at least a `"kind"` field
    /// matching one of the `PermissionRequest` variants defined in
    /// `teg_lang::dialogue::permissions`. Unknown or malformed requests are
    /// silently dropped (the snapshot is returned unchanged).
    ///
    /// On success the permission is applied and the change is recorded in the
    /// log. On denial the log records a `PermissionDenied` entry and the
    /// sheet is unchanged. Either way, the returned snapshot is current.
    pub fn apply_request(&mut self, request_json: &str) -> JsValue {
        if let Ok(req) = serde_json::from_str::<PermissionRequestJs>(request_json) {
            if let Some(perm) = req.into_permission_request(&self.engine) {
                self.engine.interpreter_request(perm);
            }
        }
        self.snapshot()
    }

    /// Return a simple auto-layout as a JSON object.
    ///
    /// Shape:
    /// ```json
    /// {
    ///   "regions": { "<hex-id>": { "x": f, "y": f, "w": f, "h": f }, ... },
    ///   "nodes":   { "<hex-id>": { "x": f, "y": f }, ... }
    /// }
    /// ```
    /// The JS canvas calls this once on load and whenever the sheet structure
    /// changes significantly (parse/reload). Users can then drag nodes/regions
    /// freely without triggering a re-layout from Rust.
    pub fn auto_layout(&self, canvas_w: f32, canvas_h: f32) -> JsValue {
        let layout = compute_js_layout(&self.engine.sheet, canvas_w, canvas_h);
        to_js(&layout)
    }

    /// Return the number of log entries currently recorded.
    ///
    /// The JS side uses this as an offset when applying incremental log
    /// updates: entries `[0, log_len)` have already been applied; only
    /// entries from `log_len` onward are new.
    pub fn log_len(&self) -> usize {
        self.engine.log.len()
    }
}

// ── Layout ────────────────────────────────────────────────────────────────────
//
// A pure-Rust, no-egui layout algorithm that mirrors the logic in
// `teg_lang::render::layout` but uses simple `[f32; 4]` rects so it
// compiles without the `native-viewer` feature.

use std::collections::HashMap;
use serde::Serialize;
use teg_lang::core::sheet::{PhemicSheet, Region};

const CANVAS_MARGIN: f32   = 20.0;
const REGION_INSET:  f32   = 28.0;
const SIBLING_GAP:   f32   =  6.0;
const NODE_ROW_H:    f32   = 56.0;

#[derive(Debug, Serialize)]
pub struct RegionBox {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Debug, Serialize)]
pub struct NodePos {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Serialize)]
pub struct JsLayout {
    pub regions: HashMap<String, RegionBox>,
    pub nodes:   HashMap<String, NodePos>,
}

fn hex(v: u64) -> String {
    format!("{:016x}", v)
}

fn compute_js_layout(sheet: &PhemicSheet, w: f32, h: f32) -> JsLayout {
    let mut layout = JsLayout {
        regions: HashMap::new(),
        nodes:   HashMap::new(),
    };
    let root_box = RegionBox {
        x: CANVAS_MARGIN,
        y: CANVAS_MARGIN,
        w: w - CANVAS_MARGIN * 2.0,
        h: h - CANVAS_MARGIN * 2.0,
    };
    layout_region(&sheet.root, root_box, &mut layout);
    layout
}

fn layout_region(region: &Region, bounds: RegionBox, layout: &mut JsLayout) {
    let id = hex(region.id.raw());

    let ix = bounds.x + REGION_INSET;
    let iy = bounds.y + REGION_INSET;
    let iw = (bounds.w - REGION_INSET * 2.0).max(0.0);
    let ih = (bounds.h - REGION_INSET * 2.0).max(0.0);

    layout.regions.insert(id, bounds);

    if iw < 10.0 || ih < 10.0 {
        return;
    }

    let n_nodes    = region.nodes.len();
    let n_children = region.children.len();

    match (n_nodes, n_children) {
        (0, 0) => {}

        (_, 0) => {
            place_nodes(&region.nodes, ix, iy, iw, ih, layout);
        }

        (0, _) => {
            distribute_children(&region.children, ix, iy, iw, ih, layout);
        }

        (_, _) => {
            let node_h = NODE_ROW_H.min(ih * 0.35);
            place_nodes(&region.nodes, ix, iy, iw, node_h, layout);
            distribute_children(
                &region.children,
                ix,
                iy + node_h + 6.0,
                iw,
                ih - node_h - 6.0,
                layout,
            );
        }
    }
}

fn place_nodes(
    nodes:  &[teg_lang::core::sheet::Node],
    x: f32, y: f32, w: f32, h: f32,
    layout: &mut JsLayout,
) {
    let n = nodes.len();
    if n == 0 { return; }
    let step = w / (n as f32 + 1.0);
    let cy = y + h * 0.5;
    for (i, node) in nodes.iter().enumerate() {
        let nx = x + step * (i as f32 + 1.0);
        layout.nodes.insert(hex(node.id.raw()), NodePos { x: nx, y: cy });
    }
}

fn distribute_children(
    children: &[Region],
    x: f32, y: f32, w: f32, h: f32,
    layout: &mut JsLayout,
) {
    let n = children.len();
    if n == 0 { return; }
    let total_gap   = SIBLING_GAP * (n as f32 - 1.0);
    let child_width = ((w - total_gap) / n as f32).max(0.0);

    for (i, child) in children.iter().enumerate() {
        let cx = x + i as f32 * (child_width + SIBLING_GAP);
        layout_region(child, RegionBox { x: cx, y, w: child_width, h }, layout);
    }
}

// ── Permission request deserialisation ───────────────────────────────────────
//
// A thin JSON-deserializable wrapper over the subset of PermissionRequest
// variants that are meaningful from the web UI. The full `PermissionRequest`
// enum lives in teg-lang and uses non-serializable types; this wrapper is the
// public surface.

use teg_lang::core::sheet::{NodeId as TNodeId, RegionId as TRegionId};
#[allow(unused_imports)]

// AddDoubleCut needs a CutMode; default to Verso (modal negation) from the web UI.
// Users can select Recto via a future UI control.
use teg_lang::core::cut::CutMode;

#[derive(serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum PermissionRequestJs {
    Erase           { node_id: String, region_id: String },
    /// Insert is JS-side only; we forward as an Erase-of-nothing for now.
    /// Full Insert requires a node spec — Phase 2.
    Iterate         { node_id: String, src_region: String, dst_region: String },
    DeIterate       { node_id: String, region_id: String },
    AddDoubleCut    { region_id: String },
    RemoveDoubleCut { region_id: String },
    ApplyMacro      { macro_id: String, region_id: String },
    ApplyRule       { rule_name: String, region_id: String },
    ModalAffirmation { region_id: String },
}

impl PermissionRequestJs {
    fn into_permission_request(self, _engine: &PropagationEngine) -> Option<PermissionRequest> {
        fn parse_id(s: &str) -> Option<u64> {
            u64::from_str_radix(s, 16).ok()
        }

        Some(match self {
            PermissionRequestJs::Erase { node_id, region_id } =>
                PermissionRequest::Erase {
                    node_id:   TNodeId::from_raw(parse_id(&node_id)?),
                    region_id: TRegionId::from_raw(parse_id(&region_id)?),
                },
            PermissionRequestJs::Iterate { node_id, src_region, dst_region } =>
                PermissionRequest::Iterate {
                    node_id: TNodeId::from_raw(parse_id(&node_id)?),
                    src:     TRegionId::from_raw(parse_id(&src_region)?),
                    dst:     TRegionId::from_raw(parse_id(&dst_region)?),
                },
            PermissionRequestJs::DeIterate { node_id, region_id } =>
                PermissionRequest::DeIterate {
                    node_id:   TNodeId::from_raw(parse_id(&node_id)?),
                    region_id: TRegionId::from_raw(parse_id(&region_id)?),
                },
            PermissionRequestJs::AddDoubleCut { region_id } =>
                PermissionRequest::AddDoubleCut {
                    region_id: TRegionId::from_raw(parse_id(&region_id)?),
                    mode:      CutMode::Verso,
                },
            PermissionRequestJs::RemoveDoubleCut { region_id } =>
                PermissionRequest::RemoveDoubleCut {
                    outer_region_id: TRegionId::from_raw(parse_id(&region_id)?),
                },
            PermissionRequestJs::ApplyMacro { macro_id, region_id } => {
                use teg_lang::core::pattern::MacroId;
                PermissionRequest::ApplyMacro {
                    macro_id:  MacroId::from_raw(parse_id(&macro_id)?),
                    region_id: TRegionId::from_raw(parse_id(&region_id)?),
                }
            },
            PermissionRequestJs::ApplyRule { rule_name, region_id } =>
                PermissionRequest::ApplyRule {
                    rule_name,
                    region_id: TRegionId::from_raw(parse_id(&region_id)?),
                },
            PermissionRequestJs::ModalAffirmation { region_id } =>
                PermissionRequest::ModalAffirmation {
                    outer_region_id: TRegionId::from_raw(parse_id(&region_id)?),
                },
        })
    }
}
