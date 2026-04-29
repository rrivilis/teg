/// WASM/web serialisation schema for the Phemic sheet.
///
/// `SheetSnapshot` is the single serialisable representation of the full engine
/// state. The WASM bridge returns one on every mutation; the JS side applies it
/// to its Loro document inside a single transaction (one subscription fire, one
/// SVG update).
///
/// ## Loro document layout
///
/// The Loro doc holds seven named containers. Each key below is passed verbatim
/// to `doc.getMap(key)` or `doc.getList(key)` on the JS side.
///
/// | Container   | Loro type | Contents                                        |
/// |-------------|-----------|--------------------------------------------------|
/// | `sheet`     | LoroMap   | Single key `"meta"` → JSON-encoded `SheetMeta`  |
/// | `regions`   | LoroMap   | region_id → JSON-encoded `RegionRecord`          |
/// | `nodes`     | LoroMap   | node_id → JSON-encoded `NodeRecord`              |
/// | `edges`     | LoroMap   | edge_id → JSON-encoded `EdgeRecord`              |
/// | `ref_edges` | LoroMap   | ref_edge_id → JSON-encoded `RefEdgeRecord`       |
/// | `macros`    | LoroMap   | macro_id → JSON-encoded `MacroRecord`            |
/// | `log`       | LoroList  | append-only; each item JSON-encoded `LogEntry`   |
///
/// IDs are serialised as 16-character lowercase hex strings (zero-padded u64).
/// This gives stable, sortable, human-readable keys.
///
/// All state containers (`regions`, `nodes`, `edges`, `ref_edges`, `macros`)
/// are replaced wholesale on each snapshot. Only `log` is treated as
/// append-only — the JS side tracks how many entries it has already consumed
/// and only appends new ones.
///
/// ## Invariant
///
/// A `SheetSnapshot` is always a *complete* snapshot of the engine state at the
/// moment of serialisation. The WASM bridge never emits partial or incremental
/// diffs in Phase 1. Incremental op emission is a Phase 2 concern once the
/// engine is instrumented to emit structured change events.
use std::collections::HashMap;

use serde::Serialize;

use crate::core::{
    cut::CutMode,
    pattern::{PatternAtom, SubgraphPattern},
    sheet::{Edge, NodeKind, Region, RegionId, SheetMode},
    tincture::{CrossingValidity, Tincture, TinctureClass},
};
use crate::dialogue::{
    engine::PropagationEngine,
    log::{DialogueEntry, ObservationKind, PermissionKind},
    permissions::DenialReason,
};

// ── ID & enum serialisation helpers ───────────────────────────────────────────

fn hex(v: u64) -> String {
    format!("{:016x}", v)
}

fn tincture_str(t: Tincture) -> &'static str {
    match t {
        Tincture::Argent             => "argent",
        Tincture::Or                 => "or",
        Tincture::Azure              => "azure",
        Tincture::Sable              => "sable",
        Tincture::Gules              => "gules",
        Tincture::Purpure            => "purpure",
        Tincture::Vert               => "vert",
        Tincture::Vair               => "vair",
        Tincture::PotentCounterPotent => "potent_counter_potent",
        Tincture::Ermine             => "ermine",
    }
}

fn tincture_class_str(t: Tincture) -> &'static str {
    match t.class() {
        TinctureClass::Metal => "metal",
        TinctureClass::Color => "color",
        TinctureClass::Fur   => "fur",
    }
}

fn cut_str(c: CutMode) -> &'static str {
    match c {
        CutMode::Verso => "verso",
        CutMode::Recto => "recto",
    }
}

fn node_kind_str(k: NodeKind) -> &'static str {
    match k {
        NodeKind::Value     => "value",
        NodeKind::Predicate => "predicate",
        NodeKind::Action    => "action",
        NodeKind::Modal     => "modal",
    }
}

fn sheet_mode_str(m: SheetMode) -> &'static str {
    match m {
        SheetMode::Assertion    => "assertion",
        SheetMode::Interrogation => "interrogation",
        SheetMode::Destination  => "destination",
    }
}

fn crossing_str(c: CrossingValidity) -> &'static str {
    match c {
        CrossingValidity::IntraRegion        => "intra_region",
        CrossingValidity::Valid              => "valid",
        CrossingValidity::RequiresAnnotation => "requires_annotation",
        CrossingValidity::Invalid            => "invalid",
    }
}

fn firing_str(t: Tincture) -> &'static str {
    match t.class() {
        TinctureClass::Fur   => "auto",
        TinctureClass::Color => "manual",
        TinctureClass::Metal => "once",
    }
}

fn permission_str(p: PermissionKind) -> &'static str {
    match p {
        PermissionKind::Erasure           => "erasure",
        PermissionKind::Insertion         => "insertion",
        PermissionKind::Iteration         => "iteration",
        PermissionKind::DeIteration       => "de_iteration",
        PermissionKind::AddDoubleCut      => "add_double_cut",
        PermissionKind::RemoveDoubleCut   => "remove_double_cut",
        PermissionKind::ApplyRule         => "apply_rule",
        PermissionKind::ModalAffirmation  => "modal_affirmation",
        PermissionKind::MacroApplication  => "macro_application",
    }
}

fn observation_str(o: ObservationKind) -> &'static str {
    match o {
        ObservationKind::MixedVersoRecto => "mixed_verso_recto",
        ObservationKind::MixedRectoVerso => "mixed_recto_verso",
        ObservationKind::StrandedNecessity => "stranded_necessity",
    }
}

fn denial_reason_str(r: &DenialReason) -> String {
    format!("{:?}", r)
}

// ── Record types ──────────────────────────────────────────────────────────────

/// Top-level sheet metadata. Stored under key `"meta"` in the `sheet` LoroMap.
#[derive(Debug, Serialize)]
pub struct SheetMeta {
    /// `"assertion"` | `"interrogation"` | `"destination"`
    pub mode: &'static str,
    /// Hex ID of the root region (the Phemic sheet surface).
    pub root_region_id: String,
}

/// One region in the tree. Stored keyed by its hex ID in the `regions` LoroMap.
#[derive(Debug, Serialize)]
pub struct RegionRecord {
    pub id: String,
    /// `null` for the root region; hex ID of the parent for every cut-region.
    pub parent_id: Option<String>,
    /// Tincture string, e.g. `"azure"`.
    pub tincture: &'static str,
    /// `"metal"` | `"color"` | `"fur"`.
    pub tincture_class: &'static str,
    /// `"recto"` | `"verso"` | `null` for the root.
    pub cut: Option<&'static str>,
    /// Ordered list of node hex IDs in this region (not children).
    pub node_ids: Vec<String>,
    /// Ordered list of child region hex IDs.
    pub child_ids: Vec<String>,
    /// Ordered list of intra-region edge hex IDs.
    pub edge_ids: Vec<String>,
    /// How many cuts this region is nested inside (root = 0).
    pub nesting_depth: usize,
}

/// One node. Stored keyed by hex ID in the `nodes` LoroMap.
#[derive(Debug, Serialize)]
pub struct NodeRecord {
    pub id: String,
    pub region_id: String,
    pub label: String,
    /// `"value"` | `"predicate"` | `"action"` | `"modal"`.
    pub kind: &'static str,
    pub tincture: &'static str,
    pub tincture_class: &'static str,
}

/// One intra-region edge. Stored keyed by hex ID in the `edges` LoroMap.
#[derive(Debug, Serialize)]
pub struct EdgeRecord {
    pub id: String,
    /// `"identity"` | `"dependency"`.
    pub kind: &'static str,
    pub src: String,
    pub tgt: String,
    pub region_id: String,
}

/// One cross-region reference edge. Stored keyed by hex ID in `ref_edges`.
#[derive(Debug, Serialize)]
pub struct RefEdgeRecord {
    pub id: String,
    pub src: String,
    pub src_tincture: &'static str,
    pub tgt: String,
    pub tgt_tincture: &'static str,
    /// `"intra_region"` | `"valid"` | `"requires_annotation"` | `"invalid"`.
    pub crossing: &'static str,
}

/// Serialised form of a `PatternAtom`.
#[derive(Debug, Serialize)]
pub struct PatternAtomSer {
    /// `"var"` | `"literal"`.
    pub kind: &'static str,
    /// Variable name (only present when `kind == "var"`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Node kind string (only present when `kind == "literal"`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node_kind: Option<&'static str>,
    /// Literal label (only present when `kind == "literal"`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// Serialised form of a `PatternNode`.
#[derive(Debug, Serialize)]
pub struct PatternNodeSer {
    pub index: usize,
    pub atom: PatternAtomSer,
}

/// Serialised form of a `PatternEdge`.
#[derive(Debug, Serialize)]
pub struct PatternEdgeSer {
    pub src_idx: usize,
    pub tgt_idx: usize,
    /// `true` = Dependency (directed); `false` = Identity (undirected).
    pub directed: bool,
}

/// Serialised form of a `SubgraphPattern`.
#[derive(Debug, Serialize)]
pub struct PatternSer {
    pub nodes: Vec<PatternNodeSer>,
    pub edges: Vec<PatternEdgeSer>,
}

/// One macro definition. Stored keyed by hex ID in the `macros` LoroMap.
#[derive(Debug, Serialize)]
pub struct MacroRecord {
    pub id: String,
    pub name: String,
    pub tincture: &'static str,
    pub tincture_class: &'static str,
    /// `"auto"` (Fur) | `"manual"` (Color) | `"once"` (Metal).
    pub firing: &'static str,
    pub lhs: PatternSer,
    pub rhs: PatternSer,
}

// ── Log entry ─────────────────────────────────────────────────────────────────

/// Serialised form of `DialogueEntry`. One item per entry in the `log` LoroList.
///
/// The `kind` field is the discriminant tag; all other fields are entry-specific.
/// This mirrors the `DialogueEntry` enum exactly.
#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LogEntry {
    Inscription {
        node_id: String,
        region_id: String,
        tincture: &'static str,
    },
    RegionAdded {
        region_id: String,
        parent_id: String,
        tincture: &'static str,
        cut: &'static str,
    },
    ReferenceEdgeAdded {
        src_node: String,
        src_tincture: &'static str,
        tgt_node: String,
        tgt_tincture: &'static str,
    },
    MacroInscribed {
        macro_id: String,
        name: String,
        tincture: &'static str,
    },
    MacroFired {
        macro_id: String,
        name: String,
        region_id: String,
        nodes_removed: usize,
        nodes_inserted: usize,
    },
    PermissionApplied {
        permission: &'static str,
        region_id: String,
        tincture: &'static str,
    },
    PermissionDenied {
        permission: &'static str,
        reason: String,
    },
    Fixpoint {
        auto_eliminations: usize,
        manual_processed: usize,
        mixed_mode_double_cuts: usize,
    },
    Observation {
        observation: &'static str,
        region_id: String,
    },
    InferenceFired {
        rule_name: String,
        region_ids: Vec<String>,
    },
    ModalAffirmation {
        outer_region: String,
        tincture: &'static str,
        node_id: String,
    },
}

// ── Top-level snapshot ────────────────────────────────────────────────────────

/// Complete serialisable state of a `PropagationEngine`.
///
/// Returned by every mutating WASM method. The JS side applies it to the
/// Loro document inside a single `doc.transact(...)` call.
#[derive(Debug, Serialize)]
pub struct SheetSnapshot {
    pub sheet:     SheetMeta,
    pub regions:   HashMap<String, RegionRecord>,
    pub nodes:     HashMap<String, NodeRecord>,
    pub edges:     HashMap<String, EdgeRecord>,
    pub ref_edges: HashMap<String, RefEdgeRecord>,
    pub macros:    HashMap<String, MacroRecord>,
    /// Full log. The JS side tracks `log_offset` (the length it has already
    /// applied) and only appends entries from `log_offset` onward.
    pub log: Vec<LogEntry>,
}

impl SheetSnapshot {
    pub fn from_engine(engine: &PropagationEngine) -> Self {
        let sheet = &engine.sheet;

        let mut snap = SheetSnapshot {
            sheet: SheetMeta {
                mode: sheet_mode_str(sheet.mode),
                root_region_id: hex(sheet.root.id.raw()),
            },
            regions:   HashMap::new(),
            nodes:     HashMap::new(),
            edges:     HashMap::new(),
            ref_edges: HashMap::new(),
            macros:    HashMap::new(),
            log:       Vec::new(),
        };

        // Walk the region tree.
        collect_region(&sheet.root, None, 0, sheet.root.id, &mut snap);

        // Cross-region reference edges.
        for re in &sheet.cross_edges {
            let id = hex(re.id.raw());
            snap.ref_edges.insert(id.clone(), RefEdgeRecord {
                id,
                src:          hex(re.src.raw()),
                src_tincture: tincture_str(re.src_tincture),
                tgt:          hex(re.tgt.raw()),
                tgt_tincture: tincture_str(re.tgt_tincture),
                crossing:     crossing_str(re.crossing),
            });
        }

        // Macros.
        for m in &sheet.macros {
            let id = hex(m.id.raw());
            snap.macros.insert(id.clone(), MacroRecord {
                id,
                name:           m.name.clone(),
                tincture:       tincture_str(m.tincture),
                tincture_class: tincture_class_str(m.tincture),
                firing:         firing_str(m.tincture),
                lhs:            serialise_pattern(&m.lhs),
                rhs:            serialise_pattern(&m.rhs),
            });
        }

        // Dialogue log.
        for entry in engine.log.entries() {
            if let Some(log_entry) = serialise_log_entry(entry) {
                snap.log.push(log_entry);
            }
        }

        snap
    }
}

// ── Region tree walker ────────────────────────────────────────────────────────

fn collect_region(
    region:    &Region,
    parent_id: Option<RegionId>,
    depth:     usize,
    root_id:   RegionId,
    snap:      &mut SheetSnapshot,
) {
    let id_str = hex(region.id.raw());
    let tincture = region.tincture;

    let node_ids: Vec<String> = region.nodes.iter().map(|n| hex(n.id.raw())).collect();
    let child_ids: Vec<String> = region.children.iter().map(|c| hex(c.id.raw())).collect();
    let edge_ids: Vec<String> = region.edges.iter().map(|e| hex(e.id().raw())).collect();

    snap.regions.insert(id_str.clone(), RegionRecord {
        id:             id_str.clone(),
        parent_id:      parent_id.map(|p| hex(p.raw())),
        tincture:       tincture_str(tincture),
        tincture_class: tincture_class_str(tincture),
        cut:            region.cut.map(cut_str),
        node_ids:       node_ids.clone(),
        child_ids,
        edge_ids,
        nesting_depth:  depth,
    });

    // Nodes.
    for node in &region.nodes {
        let nid = hex(node.id.raw());
        snap.nodes.insert(nid.clone(), NodeRecord {
            id:             nid,
            region_id:      id_str.clone(),
            label:          node.label.clone(),
            kind:           node_kind_str(node.kind),
            tincture:       tincture_str(tincture),
            tincture_class: tincture_class_str(tincture),
        });
    }

    // Intra-region edges.
    for edge in &region.edges {
        let eid = hex(edge.id().raw());
        let (kind_str, src, tgt) = match edge {
            Edge::Identity   { src, tgt, .. } => ("identity",   *src, *tgt),
            Edge::Dependency { src, tgt, .. } => ("dependency", *src, *tgt),
        };
        snap.edges.insert(eid.clone(), EdgeRecord {
            id:        eid,
            kind:      kind_str,
            src:       hex(src.raw()),
            tgt:       hex(tgt.raw()),
            region_id: id_str.clone(),
        });
    }

    // Recurse.
    for child in &region.children {
        collect_region(child, Some(region.id), depth + 1, root_id, snap);
    }
}

// ── Pattern serialisation ─────────────────────────────────────────────────────

fn serialise_pattern(pattern: &SubgraphPattern) -> PatternSer {
    PatternSer {
        nodes: pattern.nodes.iter().map(|n| PatternNodeSer {
            index: n.index,
            atom: match &n.atom {
                PatternAtom::Var(name) => PatternAtomSer {
                    kind: "var",
                    name: Some(name.clone()),
                    node_kind: None,
                    label: None,
                },
                PatternAtom::Literal { kind, label } => PatternAtomSer {
                    kind: "literal",
                    name: None,
                    node_kind: Some(node_kind_str(*kind)),
                    label: Some(label.clone()),
                },
            },
        }).collect(),
        edges: pattern.edges.iter().map(|e| PatternEdgeSer {
            src_idx:  e.src_index,
            tgt_idx:  e.tgt_index,
            directed: e.directed,
        }).collect(),
    }
}

// ── Log entry serialisation ───────────────────────────────────────────────────

fn serialise_log_entry(entry: &DialogueEntry) -> Option<LogEntry> {
    Some(match entry {
        DialogueEntry::Inscription { node_id, region_id, tincture } =>
            LogEntry::Inscription {
                node_id:   hex(node_id.raw()),
                region_id: hex(region_id.raw()),
                tincture:  tincture_str(*tincture),
            },

        DialogueEntry::RegionAdded { region_id, parent_id, tincture, cut } =>
            LogEntry::RegionAdded {
                region_id: hex(region_id.raw()),
                parent_id: hex(parent_id.raw()),
                tincture:  tincture_str(*tincture),
                cut:       cut_str(*cut),
            },

        DialogueEntry::ReferenceEdgeAdded { src_node, src_tincture, tgt_node, tgt_tincture } =>
            LogEntry::ReferenceEdgeAdded {
                src_node:     hex(src_node.raw()),
                src_tincture: tincture_str(*src_tincture),
                tgt_node:     hex(tgt_node.raw()),
                tgt_tincture: tincture_str(*tgt_tincture),
            },

        DialogueEntry::MacroInscribed { macro_id, name, tincture } =>
            LogEntry::MacroInscribed {
                macro_id: hex(macro_id.raw()),
                name:     name.clone(),
                tincture: tincture_str(*tincture),
            },

        DialogueEntry::MacroFired { macro_id, name, region, nodes_removed, nodes_inserted } =>
            LogEntry::MacroFired {
                macro_id:       hex(macro_id.raw()),
                name:           name.clone(),
                region_id:      hex(region.raw()),
                nodes_removed:  *nodes_removed,
                nodes_inserted: *nodes_inserted,
            },

        DialogueEntry::PermissionApplied { kind, region, tincture } =>
            LogEntry::PermissionApplied {
                permission: permission_str(*kind),
                region_id:  hex(region.raw()),
                tincture:   tincture_str(*tincture),
            },

        DialogueEntry::PermissionDenied { kind, reason } =>
            LogEntry::PermissionDenied {
                permission: permission_str(*kind),
                reason:     denial_reason_str(reason),
            },

        DialogueEntry::Fixpoint { auto_eliminations, manual_processed, mixed_mode_double_cuts } =>
            LogEntry::Fixpoint {
                auto_eliminations:    *auto_eliminations,
                manual_processed:     *manual_processed,
                mixed_mode_double_cuts: *mixed_mode_double_cuts,
            },

        DialogueEntry::Observation { kind, region } =>
            LogEntry::Observation {
                observation: observation_str(*kind),
                region_id:   hex(region.raw()),
            },

        DialogueEntry::InferenceFired { rule_name, regions } =>
            LogEntry::InferenceFired {
                rule_name:  rule_name.to_string(),
                region_ids: regions.iter().map(|r| hex(r.raw())).collect(),
            },

        DialogueEntry::ModalAffirmation { outer_region, tincture, node_id } =>
            LogEntry::ModalAffirmation {
                outer_region: hex(outer_region.raw()),
                tincture:     tincture_str(*tincture),
                node_id:      hex(node_id.raw()),
            },
    })
}
