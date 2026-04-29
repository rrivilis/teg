use std::sync::atomic::{AtomicU64, Ordering};

use thiserror::Error;

use crate::core::cut::CutMode;
use crate::core::pattern::{MacroDef, MacroId};
use crate::core::tincture::{CrossingValidity, Tincture};

// ── ID generation ─────────────────────────────────────────────────────────────

// Global monotonic counter. All IDs in a process share a namespace,
// so no two regions, nodes, or edges can accidentally share an ID.
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn next_id() -> u64 {
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

/// Opaque identity for a Node. No tincture — that comes from the containing Region.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NodeId(u64);

/// Opaque identity for an intra-region Edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EdgeId(u64);

/// Opaque identity for a Region.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RegionId(u64);

/// Opaque identity for a cross-region ReferenceEdge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RefEdgeId(u64);

impl NodeId    {
    pub fn new() -> Self { Self(next_id()) }
    pub fn from_raw(v: u64) -> Self { Self(v) }
    pub fn raw(self) -> u64 { self.0 }
}
impl EdgeId    {
    pub fn new() -> Self { Self(next_id()) }
    pub fn raw(self) -> u64 { self.0 }
}
impl RegionId  {
    pub fn new() -> Self { Self(next_id()) }
    pub fn from_raw(v: u64) -> Self { Self(v) }
    pub fn raw(self) -> u64 { self.0 }
}
impl RefEdgeId {
    pub fn new() -> Self { Self(next_id()) }
    pub fn raw(self) -> u64 { self.0 }
}

impl Default for NodeId    { fn default() -> Self { Self::new() } }
impl Default for EdgeId    { fn default() -> Self { Self::new() } }
impl Default for RegionId  { fn default() -> Self { Self::new() } }
impl Default for RefEdgeId { fn default() -> Self { Self::new() } }

// ── Nodes ─────────────────────────────────────────────────────────────────────

/// The functional role of a node, independent of its tincture context.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeKind {
    /// A data constant or named individual.
    Value,
    /// A property or relation; its arguments are edges to other nodes.
    Predicate,
    /// An effectful operation. Semantically primary on Fur-tincture regions.
    Action,
    /// A modal node inserted by the ModalAffirmation operation.
    /// Represents an explicit □_t(G) or ◇_t(G) claim as a single labelled node.
    /// Created when a mixed-mode double-cut structure is made canonical.
    Modal,
}

/// A node on the Phemic sheet.
///
/// No tincture field. No position. Tincture is determined by the Region
/// the node inhabits. Position is a rendering concern and lives in a
/// separate LayoutStore.
#[derive(Debug, Clone)]
pub struct Node {
    pub id:    NodeId,
    pub kind:  NodeKind,
    pub label: String,
}

impl Node {
    pub fn new(kind: NodeKind, label: impl Into<String>) -> Self {
        Self { id: NodeId::new(), kind, label: label.into() }
    }

    pub fn value(label: impl Into<String>) -> Self {
        Self::new(NodeKind::Value, label)
    }

    pub fn predicate(label: impl Into<String>) -> Self {
        Self::new(NodeKind::Predicate, label)
    }

    pub fn action(label: impl Into<String>) -> Self {
        Self::new(NodeKind::Action, label)
    }
}

// ── Intra-region edges ────────────────────────────────────────────────────────

/// An edge whose both endpoints lie within the same Region (or its subregions
/// at the same tincture class). Lives in Region.edges.
///
/// Cross-tincture-class edges are ReferenceEdges and live at PhemicSheet level.
#[derive(Debug, Clone)]
pub enum Edge {
    /// A line of identity: asserts that src and tgt refer to the same individual
    /// (of whatever ontological grade the enclosing tincture specifies).
    Identity { id: EdgeId, src: NodeId, tgt: NodeId },
    /// A dependency line: directed; tgt's existence or value depends on src's.
    Dependency { id: EdgeId, src: NodeId, tgt: NodeId },
}

impl Edge {
    pub fn identity(src: NodeId, tgt: NodeId) -> Self {
        Edge::Identity { id: EdgeId::new(), src, tgt }
    }

    pub fn dependency(src: NodeId, tgt: NodeId) -> Self {
        Edge::Dependency { id: EdgeId::new(), src, tgt }
    }

    pub fn id(&self) -> EdgeId {
        match self {
            Edge::Identity { id, .. } | Edge::Dependency { id, .. } => *id,
        }
    }

    pub fn src(&self) -> NodeId {
        match self {
            Edge::Identity { src, .. } | Edge::Dependency { src, .. } => *src,
        }
    }

    pub fn tgt(&self) -> NodeId {
        match self {
            Edge::Identity { tgt, .. } | Edge::Dependency { tgt, .. } => *tgt,
        }
    }
}

// ── Cross-region reference edges ──────────────────────────────────────────────

/// A reference edge crosses a tincture-class boundary.
///
/// In Peirce's terminology: a 'reference' relates subjects of *different
/// categories of being*. It is not a coercion. It is a primitive relation
/// whose semantics depend on the specific tincture pair it bridges.
///
/// Lives at PhemicSheet.cross_edges, not inside any Region.
#[derive(Debug, Clone)]
pub struct ReferenceEdge {
    pub id:           RefEdgeId,
    pub src:          NodeId,
    pub src_tincture: Tincture,
    pub tgt:          NodeId,
    pub tgt_tincture: Tincture,
    /// Precomputed at construction. Used by the permission engine and renderer.
    pub crossing:     CrossingValidity,
}

impl ReferenceEdge {
    pub fn new(
        src: NodeId,
        src_tincture: Tincture,
        tgt: NodeId,
        tgt_tincture: Tincture,
    ) -> Self {
        let crossing = src_tincture.can_reference(tgt_tincture);
        Self {
            id: RefEdgeId::new(),
            src,
            src_tincture,
            tgt,
            tgt_tincture,
            crossing,
        }
    }
}

// ── Region ────────────────────────────────────────────────────────────────────

/// A tincture-annotated subgraph of the Phemic sheet.
///
/// The region tree is the primary structure of a TEG-Lang program.
/// - Every node lives in exactly one region.
/// - The tincture of the region is the ontological type of all its nodes.
/// - Nested regions (children) are introduced by cuts.
/// - Cut parity (even/odd nesting depth from the root) controls what
///   permissions are valid in this region.
#[derive(Debug, Clone)]
pub struct Region {
    pub id:       RegionId,
    pub tincture: Tincture,
    /// None only for the Phemic sheet root. Some(mode) for every cut-introduced region.
    pub cut:      Option<CutMode>,
    pub nodes:    Vec<Node>,
    /// Intra-region edges only. Both endpoints must be in this region or its subtree.
    pub edges:    Vec<Edge>,
    /// Nested sub-regions introduced by cuts within this region.
    pub children: Vec<Region>,
}

impl Region {
    /// Create a new region introduced by a cut.
    pub fn new(tincture: Tincture, cut: CutMode) -> Self {
        Self {
            id:       RegionId::new(),
            tincture,
            cut:      Some(cut),
            nodes:    Vec::new(),
            edges:    Vec::new(),
            children: Vec::new(),
        }
    }

    /// Create the root region of a Phemic sheet (no enclosing cut).
    pub fn root(tincture: Tincture) -> Self {
        Self {
            id:       RegionId::new(),
            tincture,
            cut:      None,
            nodes:    Vec::new(),
            edges:    Vec::new(),
            children: Vec::new(),
        }
    }

    // ── Parity & depth ────────────────────────────────────────────────────────

    /// The nesting depth of `target` within this subtree.
    /// Returns `Some(0)` if this region IS the target, `None` if not found.
    pub fn depth_of(&self, target: RegionId) -> Option<usize> {
        self.depth_of_inner(target, 0)
    }

    fn depth_of_inner(&self, target: RegionId, depth: usize) -> Option<usize> {
        if self.id == target {
            return Some(depth);
        }
        self.children.iter().find_map(|c| c.depth_of_inner(target, depth + 1))
    }

    /// True if this region is inside an even number of cuts from `root`
    /// (including zero — the root itself is evenly enclosed).
    ///
    /// Even enclosure = "positive" area = graphs here are asserted.
    /// Permission 1 (Erasure) requires even enclosure.
    pub fn is_evenly_enclosed(&self, root: &Region) -> bool {
        root.depth_of(self.id).map(|d| d.is_multiple_of(2)).unwrap_or(false)
    }

    /// True if this region is inside an odd number of cuts from `root`.
    ///
    /// Odd enclosure = "negative" area = graphs here are denied.
    /// Permission 2 (Insertion) requires odd enclosure.
    pub fn is_oddly_enclosed(&self, root: &Region) -> bool {
        root.depth_of(self.id).map(|d| !d.is_multiple_of(2)).unwrap_or(false)
    }

    // ── Lookup ────────────────────────────────────────────────────────────────

    /// Find a region by ID in this subtree.
    pub fn find(&self, target: RegionId) -> Option<&Region> {
        if self.id == target {
            return Some(self);
        }
        self.children.iter().find_map(|c| c.find(target))
    }

    /// Find a region by ID in this subtree, mutably.
    pub fn find_mut(&mut self, target: RegionId) -> Option<&mut Region> {
        if self.id == target {
            return Some(self);
        }
        self.children.iter_mut().find_map(|c| c.find_mut(target))
    }

    /// Find the region that directly contains the given node.
    pub fn region_of_node(&self, node_id: NodeId) -> Option<&Region> {
        if self.nodes.iter().any(|n| n.id == node_id) {
            return Some(self);
        }
        self.children.iter().find_map(|c| c.region_of_node(node_id))
    }

    /// Find a node by ID in this subtree.
    pub fn find_node(&self, node_id: NodeId) -> Option<&Node> {
        if let Some(n) = self.nodes.iter().find(|n| n.id == node_id) {
            return Some(n);
        }
        self.children.iter().find_map(|c| c.find_node(node_id))
    }

    // ── Mutation ──────────────────────────────────────────────────────────────

    pub fn insert_node(&mut self, node: Node) {
        self.nodes.push(node);
    }

    pub fn insert_edge(&mut self, edge: Edge) {
        self.edges.push(edge);
    }

    pub fn insert_child(&mut self, child: Region) -> RegionId {
        let id = child.id;
        self.children.push(child);
        id
    }

    /// Remove a node by ID from this region directly (not recursively).
    /// Returns the node if found, None otherwise.
    pub fn remove_node_direct(&mut self, node_id: NodeId) -> Option<Node> {
        self.nodes
            .iter()
            .position(|n| n.id == node_id)
            .map(|i| self.nodes.remove(i))
    }

    /// Remove an edge by ID from this region directly (not recursively).
    pub fn remove_edge_direct(&mut self, edge_id: EdgeId) -> Option<Edge> {
        self.edges
            .iter()
            .position(|e| e.id() == edge_id)
            .map(|i| self.edges.remove(i))
    }

    // ── Traversal ─────────────────────────────────────────────────────────────

    /// Collect references to all regions in depth-first order (self first).
    pub fn all_regions(&self) -> Vec<&Region> {
        let mut out = vec![self];
        for child in &self.children {
            out.extend(child.all_regions());
        }
        out
    }

    /// Collect all (region_ref, depth) pairs in depth-first order.
    pub fn all_regions_with_depth(&self) -> Vec<(&Region, usize)> {
        let mut out = Vec::new();
        self.collect_with_depth(0, &mut out);
        out
    }

    fn collect_with_depth<'a>(&'a self, depth: usize, acc: &mut Vec<(&'a Region, usize)>) {
        acc.push((self, depth));
        for child in &self.children {
            child.collect_with_depth(depth + 1, acc);
        }
    }
}

// ── Phemic Sheet ──────────────────────────────────────────────────────────────

/// The three canonical illocutionary modes of the Phemic sheet.
/// Determined by the tincture of the outermost rim.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SheetMode {
    /// Argent rim — declarative propositions. Scribing G asserts G is true.
    Assertion,
    /// Azure rim — open questions. Scribing G poses G as an inquiry.
    Interrogation,
    /// Fur rim (typically Vair) — resolutions, commands.
    /// Scribing G commits to G as a goal or imperative.
    Destination,
}

/// The Phemic sheet: the total computational surface.
///
/// The rim tincture determines the illocutionary force of everything on it.
/// The same graph inscribed on different sheets has categorically different
/// meaning — not different truth values, but different speech-act types.
///
/// Cross-region reference edges live here, not inside any Region, because
/// they span the region tree and belong at the level that can see both endpoints.
///
/// Macro definitions (`macros`) are first-class graph elements inscribed on the
/// sheet by the Graphist. Their tincture governs when and how they fire during
/// fixpoint evaluation. They are not external code — they are part of the shared
/// artifact and are recorded faithfully in the dialogue log.
pub struct PhemicSheet {
    pub mode:        SheetMode,
    /// The root region — introduced by no cut, carries the rim tincture.
    pub root:        Region,
    /// All cross-tincture-class edges on this sheet.
    /// Indexed here so the propagation engine can enumerate them without
    /// a full tree walk when checking which subgraphs are affected by a change.
    pub cross_edges: Vec<ReferenceEdge>,
    /// First-class macro definitions inscribed on this sheet.
    /// Fur-class macros auto-fire during fixpoint passes; others require
    /// an explicit `ApplyMacro` permission request from the Interpreter.
    pub macros: Vec<MacroDef>,
}

impl PhemicSheet {
    pub fn new(mode: SheetMode, root_tincture: Tincture) -> Self {
        Self {
            mode,
            root: Region::root(root_tincture),
            cross_edges: Vec::new(),
            macros: Vec::new(),
        }
    }

    /// Sheet of Assertion: argent rim, default for ordinary logical propositions.
    pub fn assertion() -> Self {
        Self::new(SheetMode::Assertion, Tincture::Argent)
    }

    /// Sheet of Interrogation: azure rim.
    pub fn interrogation() -> Self {
        Self::new(SheetMode::Interrogation, Tincture::Azure)
    }

    /// Sheet of Destination: vair rim (commanded outcomes).
    pub fn destination() -> Self {
        Self::new(SheetMode::Destination, Tincture::Vair)
    }

    // ── Cross-region edges ─────────────────────────────────────────────────────

    /// Add a reference edge between nodes in different tincture classes.
    ///
    /// Returns the new edge's ID on success.
    /// Returns `CrossingError::Invalid` if the crossing direction is forbidden.
    /// A `RequiresAnnotation` crossing is accepted but the caller is responsible
    /// for ensuring the skip-level semantics are accounted for.
    pub fn add_reference(
        &mut self,
        src: NodeId,
        src_tincture: Tincture,
        tgt: NodeId,
        tgt_tincture: Tincture,
    ) -> Result<RefEdgeId, CrossingError> {
        let edge = ReferenceEdge::new(src, src_tincture, tgt, tgt_tincture);
        match edge.crossing {
            CrossingValidity::Invalid => Err(CrossingError::Invalid {
                src_tincture,
                tgt_tincture,
            }),
            _ => {
                let id = edge.id;
                self.cross_edges.push(edge);
                Ok(id)
            }
        }
    }

    // ── Lookup ─────────────────────────────────────────────────────────────────

    pub fn find_region(&self, id: RegionId) -> Option<&Region> {
        self.root.find(id)
    }

    pub fn find_region_mut(&mut self, id: RegionId) -> Option<&mut Region> {
        self.root.find_mut(id)
    }

    pub fn region_of_node(&self, node_id: NodeId) -> Option<&Region> {
        self.root.region_of_node(node_id)
    }

    pub fn find_node(&self, node_id: NodeId) -> Option<&Node> {
        self.root.find_node(node_id)
    }

    /// All cross-region edges that touch a given region (either endpoint lives in it).
    pub fn cross_edges_touching(&self, region_id: RegionId) -> Vec<&ReferenceEdge> {
        self.cross_edges
            .iter()
            .filter(|e| {
                let src_r = self.region_of_node(e.src).map(|r| r.id);
                let tgt_r = self.region_of_node(e.tgt).map(|r| r.id);
                src_r == Some(region_id) || tgt_r == Some(region_id)
            })
            .collect()
    }

    // ── Macro management ──────────────────────────────────────────────────────

    /// Inscribe a macro definition on this sheet.
    /// Returns the macro's ID.
    pub fn add_macro(&mut self, def: MacroDef) -> MacroId {
        let id = def.id;
        self.macros.push(def);
        id
    }

    /// Find a macro by ID.
    pub fn find_macro(&self, id: MacroId) -> Option<&MacroDef> {
        self.macros.iter().find(|m| m.id == id)
    }

    /// Remove a macro by ID. Returns the removed macro, or `None` if not found.
    pub fn remove_macro(&mut self, id: MacroId) -> Option<MacroDef> {
        self.macros
            .iter()
            .position(|m| m.id == id)
            .map(|i| self.macros.remove(i))
    }
}

// ── Errors ────────────────────────────────────────────────────────────────────

#[derive(Debug, Error)]
pub enum CrossingError {
    #[error(
        "invalid tincture crossing: {src_tincture:?} → {tgt_tincture:?} \
         violates the ontological hierarchy (downward crossings are forbidden)"
    )]
    Invalid {
        src_tincture: Tincture,
        tgt_tincture: Tincture,
    },
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::tincture::Tincture;

    fn make_sheet() -> PhemicSheet {
        PhemicSheet::assertion()
    }

    // ── Node IDs are unique ────────────────────────────────────────────────────

    #[test]
    fn node_ids_are_unique() {
        let a = NodeId::new();
        let b = NodeId::new();
        assert_ne!(a, b);
    }

    #[test]
    fn region_ids_are_unique() {
        let a = RegionId::new();
        let b = RegionId::new();
        assert_ne!(a, b);
    }

    // ── Root region is evenly enclosed ────────────────────────────────────────

    #[test]
    fn root_region_is_evenly_enclosed() {
        let sheet = make_sheet();
        assert!(sheet.root.is_evenly_enclosed(&sheet.root));
        assert!(!sheet.root.is_oddly_enclosed(&sheet.root));
    }

    // ── Cut children have correct parity ─────────────────────────────────────

    #[test]
    fn one_cut_deep_is_oddly_enclosed() {
        let mut sheet = make_sheet();
        let child = Region::new(Tincture::Azure, CutMode::Verso);
        let child_id = sheet.root.insert_child(child);
        let child_ref = sheet.find_region(child_id).unwrap();
        assert!(child_ref.is_oddly_enclosed(&sheet.root));
        assert!(!child_ref.is_evenly_enclosed(&sheet.root));
    }

    #[test]
    fn two_cuts_deep_is_evenly_enclosed() {
        let mut sheet = make_sheet();
        let mut inner = Region::new(Tincture::Azure, CutMode::Verso);
        let grandchild = Region::new(Tincture::Argent, CutMode::Recto);
        let gc_id = inner.insert_child(grandchild);
        sheet.root.insert_child(inner);

        let gc = sheet.find_region(gc_id).unwrap();
        assert!(gc.is_evenly_enclosed(&sheet.root));
    }

    // ── Nodes live in the correct region ──────────────────────────────────────

    #[test]
    fn node_is_found_in_correct_region() {
        let mut sheet = make_sheet();
        let node = Node::value("socrates");
        let node_id = node.id;
        sheet.root.insert_node(node);

        let found = sheet.region_of_node(node_id).unwrap();
        assert_eq!(found.id, sheet.root.id);
    }

    #[test]
    fn node_in_child_region_is_found() {
        let mut sheet = make_sheet();
        let mut child = Region::new(Tincture::Azure, CutMode::Verso);
        let node = Node::predicate("mortal");
        let node_id = node.id;
        child.insert_node(node);
        sheet.root.insert_child(child);

        let found = sheet.region_of_node(node_id).unwrap();
        assert_eq!(found.tincture, Tincture::Azure);
    }

    // ── Cross-region edges ────────────────────────────────────────────────────

    #[test]
    fn valid_reference_edge_is_accepted() {
        let mut sheet = make_sheet();
        let actual = Node::value("socrates");
        let possible = Node::predicate("wise");
        let a_id = actual.id;
        let p_id = possible.id;
        sheet.root.insert_node(actual);

        let mut child = Region::new(Tincture::Azure, CutMode::Verso);
        child.insert_node(possible);
        sheet.root.insert_child(child);

        let result = sheet.add_reference(a_id, Tincture::Argent, p_id, Tincture::Azure);
        assert!(result.is_ok());
    }

    #[test]
    fn invalid_downward_reference_edge_is_rejected() {
        let mut sheet = make_sheet();
        let possible = Node::predicate("wise");
        let actual = Node::value("socrates");
        let p_id = possible.id;
        let a_id = actual.id;
        sheet.root.insert_node(actual);

        let mut child = Region::new(Tincture::Azure, CutMode::Verso);
        child.insert_node(possible);
        sheet.root.insert_child(child);

        // Color → Metal: invalid (downward crossing)
        let result = sheet.add_reference(p_id, Tincture::Azure, a_id, Tincture::Argent);
        assert!(result.is_err());
    }

    // ── Sheet modes ───────────────────────────────────────────────────────────

    #[test]
    fn assertion_sheet_has_argent_root() {
        let sheet = PhemicSheet::assertion();
        assert_eq!(sheet.root.tincture, Tincture::Argent);
        assert_eq!(sheet.mode, SheetMode::Assertion);
    }

    #[test]
    fn interrogation_sheet_has_azure_root() {
        let sheet = PhemicSheet::interrogation();
        assert_eq!(sheet.root.tincture, Tincture::Azure);
        assert_eq!(sheet.mode, SheetMode::Interrogation);
    }
}
