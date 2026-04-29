/// The Propagation Engine: the runtime of TEG-Lang.
///
/// ## Role model
///
/// The engine separates two roles:
///
/// - **Graphist**: inscribes initial structure onto the Phemic sheet.
///   Graphist operations are unconditional — no license check, always logged
///   as `Inscription` or `RegionAdded`. The Graphist has `&mut` access semantics.
///
/// - **Interpreter**: proposes permission applications. Each request is validated
///   against the current sheet state. The Interpreter cannot write without a
///   license check. Licensed requests are applied and logged as `PermissionApplied`;
///   denied requests are logged as `PermissionDenied` without modifying the sheet.
///
/// Phase 3 will extract these roles into `GraphistHandle<'_>` and
/// `InterpreterHandle<'_>` with lifetime-enforced access restrictions for the
/// concurrent renderer case. For Phase 2's single-threaded engine, role
/// separation is enforced by API naming convention.
///
/// ## Propagation model
///
/// The engine has two layers:
///
/// 1. **Manual**: the Interpreter explicitly submits permission requests via
///    `interpreter_request()`. These are processed immediately.
///
/// 2. **Automatic**: the engine scans the sheet for structurally reducible
///    double-cuts and eliminates them without any instruction. This is the
///    reactive core: a structural invariant that holds at all times.
///    `run_to_fixpoint()` drains both the manual queue and the auto-scan
///    until no further changes occur.
///
/// Future phases will expand the automatic layer with tincture-sensitive
/// inference rules, turning the engine into a full modal-stratified
/// fixpoint computation.
use std::collections::VecDeque;

use crate::core::cut::CutMode;
use crate::core::pattern::{MacroDef, MacroId};
use crate::core::sheet::{CrossingError, Node, NodeId, PhemicSheet, RefEdgeId, Region, RegionId};
use crate::core::tincture::Tincture;
use crate::dialogue::log::{DialogueEntry, DialogueLog, ObservationKind, PermissionKind};
use crate::dialogue::macro_match;
use crate::dialogue::permissions::{self, DenialReason, PermissionResult};
use crate::dialogue::rules;

// ── Permission request ────────────────────────────────────────────────────────

/// A fully specified permission request from the Interpreter.
/// Contains everything the permission function needs: which rule, and what to
/// apply it to. No partial requests — the Interpreter must be precise.
#[derive(Debug, Clone)]
pub enum PermissionRequest {
    Erase {
        node_id:   NodeId,
        region_id: RegionId,
    },
    Insert {
        node:      Node,
        region_id: RegionId,
    },
    Iterate {
        node_id: NodeId,
        src:     RegionId,
        dst:     RegionId,
    },
    DeIterate {
        node_id:   NodeId,
        region_id: RegionId,
    },
    AddDoubleCut {
        region_id: RegionId,
        mode:      CutMode,
    },
    RemoveDoubleCut {
        outer_region_id: RegionId,
    },
    /// Trigger a named inference rule explicitly.
    ApplyRule {
        rule_name: String,
        region_id: RegionId,
    },
    /// Apply the modal affirmation operation to make □_t(G) explicit.
    ModalAffirmation {
        outer_region_id: RegionId,
    },
    /// Apply a macro rewrite rule to a specific region.
    /// The engine will find all LHS matches in the region and apply the first.
    /// For Fur-class macros this fires automatically; for others it requires
    /// an explicit Interpreter request.
    ApplyMacro {
        macro_id:  MacroId,
        region_id: RegionId,
    },
}

// ── Fixpoint report ───────────────────────────────────────────────────────────

/// Summary of what happened during a `run_to_fixpoint()` call.
#[derive(Debug, Clone, Default)]
pub struct FixpointReport {
    /// Number of automatic double-cut eliminations that fired.
    pub auto_eliminations: usize,
    /// Number of manual permission requests that were applied.
    pub manual_applied: usize,
    /// Number of manual permission requests that were denied.
    pub manual_denied: usize,
    /// Number of fixpoint passes (outer loop iterations).
    pub passes: usize,
    /// Mixed-mode double-cut structures present at fixpoint.
    /// These are `verso_cut { recto_cut { G } }` (≡ ◇_t(¬G)) or
    /// `recto_cut { verso_cut { G } }` (≡ □_t(G)) pairs that were
    /// observed but left in place — they do not cancel and require
    /// Phase 7 modal affirmation semantics to transform.
    pub mixed_mode_double_cuts: usize,
    /// Number of inference rule firings during fixpoint.
    pub rule_firings: usize,
    /// Number of macro rewrites that fired automatically (Fur-class macros)
    /// or were applied by the Interpreter during this fixpoint run.
    pub macro_firings: usize,
}

impl FixpointReport {
    pub fn total_changes(&self) -> usize {
        self.auto_eliminations + self.manual_applied + self.rule_firings + self.macro_firings
    }
}

// ── Engine ────────────────────────────────────────────────────────────────────

pub struct PropagationEngine {
    pub sheet: PhemicSheet,
    pub log:   DialogueLog,
    queue:     VecDeque<PermissionRequest>,
}

impl PropagationEngine {
    pub fn new(sheet: PhemicSheet) -> Self {
        Self {
            sheet,
            log:   DialogueLog::new(),
            queue: VecDeque::new(),
        }
    }

    // ── Graphist operations ───────────────────────────────────────────────────
    //
    // Unconditional. The Graphist may inscribe freely. Each operation is logged
    // so the full construction history is visible.

    /// Inscribe a node onto a region. Returns the node's ID.
    /// If the region does not exist, returns an error but does not log.
    pub fn graphist_inscribe(
        &mut self,
        node: Node,
        region_id: RegionId,
    ) -> Result<NodeId, GraphistError> {
        let node_id  = node.id;
        let tincture = self
            .sheet
            .find_region(region_id)
            .ok_or(GraphistError::RegionNotFound(region_id))?
            .tincture;

        self.sheet
            .find_region_mut(region_id)
            .unwrap()
            .insert_node(node);

        self.log.push(DialogueEntry::Inscription { node_id, region_id, tincture });
        Ok(node_id)
    }

    /// Add a new region (a cut) as a child of `parent_id`.
    /// Returns the new region's ID.
    pub fn graphist_add_region(
        &mut self,
        tincture: Tincture,
        cut: CutMode,
        parent_id: RegionId,
    ) -> Result<RegionId, GraphistError> {
        let child = crate::core::sheet::Region::new(tincture, cut);
        let region_id = child.id;

        let parent = self
            .sheet
            .find_region_mut(parent_id)
            .ok_or(GraphistError::RegionNotFound(parent_id))?;

        parent.insert_child(child);

        self.log.push(DialogueEntry::RegionAdded {
            region_id,
            parent_id,
            tincture,
            cut,
        });
        Ok(region_id)
    }

    /// Inscribe a macro definition on the sheet (Graphist operation).
    ///
    /// Macro inscription is always permitted — no license check. The macro is
    /// recorded in the dialogue log and added to `sheet.macros`. Fur-class
    /// macros will auto-fire on subsequent `run_to_fixpoint` calls.
    pub fn graphist_inscribe_macro(&mut self, def: MacroDef) -> MacroId {
        let id = def.id;
        let name = def.name.clone();
        let tincture = def.tincture;
        self.sheet.add_macro(def);
        self.log.push(DialogueEntry::MacroInscribed { macro_id: id, name, tincture });
        id
    }

    /// Draw a cross-region reference edge between two nodes.
    /// Enforces the tincture-hierarchy validity rule.
    pub fn graphist_add_reference(
        &mut self,
        src: NodeId,
        src_tincture: Tincture,
        tgt: NodeId,
        tgt_tincture: Tincture,
    ) -> Result<RefEdgeId, CrossingError> {
        let id = self.sheet.add_reference(src, src_tincture, tgt, tgt_tincture)?;
        self.log.push(DialogueEntry::ReferenceEdgeAdded {
            src_node:     src,
            src_tincture,
            tgt_node:     tgt,
            tgt_tincture,
        });
        Ok(id)
    }

    // ── Interpreter operations ────────────────────────────────────────────────
    //
    // Permission-checked. The Interpreter proposes; the engine validates and
    // applies or denies. Every attempt is logged — no silent failures.

    /// Submit a permission request. Applied immediately (not queued).
    /// Returns a reference to the result (also recorded in the log).
    pub fn interpreter_request(&mut self, request: PermissionRequest) -> PermissionResult {
        let (kind, result) = self.apply_request(request);
        self.log_result(kind, &result);
        result
    }

    /// Enqueue a permission request for deferred processing during `run_to_fixpoint`.
    pub fn interpreter_enqueue(&mut self, request: PermissionRequest) {
        self.queue.push_back(request);
    }

    // ── Propagation ───────────────────────────────────────────────────────────

    /// Run the engine to fixpoint.
    ///
    /// Each pass:
    ///   1. Scan for and auto-eliminate all valid double cuts (structural reduction).
    ///   2. Process the manual queue (Interpreter requests).
    ///
    /// Repeat until a full pass produces no changes.
    ///
    /// Termination is guaranteed:
    /// - Double-cut elimination strictly reduces tree size.
    /// - Manual requests are finite (the queue is drained, not refilled here).
    /// - No permission adds structure that could create new double-cut opportunities
    ///   (add_double_cut is a manual Interpreter request and is not auto-applied).
    pub fn run_to_fixpoint(&mut self) -> FixpointReport {
        let mut report = FixpointReport::default();

        loop {
            let pass_changes_before = report.total_changes();

            // ── Auto: eliminate double cuts ───────────────────────────────────
            let dc_candidates = find_double_cut_candidates(&self.sheet.root);
            for outer_id in dc_candidates {
                let result = permissions::remove_double_cut(&mut self.sheet, outer_id);
                if result.is_applied() {
                    report.auto_eliminations += 1;
                }
                self.log_result(PermissionKind::RemoveDoubleCut, &result);
            }

            // ── Auto: inference rules ─────────────────────────────────────────
            // Scan first (immutable borrow), then apply (mutable borrow).
            use crate::dialogue::inference::InferenceRule;
            let bridge_candidates =
                rules::iteration_bridge::IterationBridgeRule.scan(&self.sheet);
            for region_id in bridge_candidates {
                // IterationBridgeRule.apply always returns false (only logs).
                rules::iteration_bridge::IterationBridgeRule
                    .apply(&mut self.sheet, &mut self.log, region_id);
            }

            // ── Auto: Fur-class macros ────────────────────────────────────────
            // Collect all (macro_id, region_id) candidates first (immutable scan),
            // then apply each match (mutable). Fur-class macros fire unconditionally.
            let fur_macro_jobs: Vec<(MacroId, RegionId)> = {
                let fur_macros: Vec<(MacroId, String, crate::core::pattern::SubgraphPattern)> = self
                    .sheet
                    .macros
                    .iter()
                    .filter(|m| m.is_auto_firing())
                    .map(|m| (m.id, m.name.clone(), m.lhs.clone()))
                    .collect();

                let all_region_ids: Vec<RegionId> = self
                    .sheet
                    .root
                    .all_regions()
                    .into_iter()
                    .map(|r| r.id)
                    .collect();

                let mut jobs = Vec::new();
                for (mid, _name, lhs) in &fur_macros {
                    for &rid in &all_region_ids {
                        let matches = macro_match::find_matches(lhs, &self.sheet, rid);
                        if !matches.is_empty() {
                            jobs.push((*mid, rid));
                        }
                    }
                }
                jobs
            };

            for (macro_id, region_id) in fur_macro_jobs {
                // Re-check: the macro may have been removed or the region changed.
                let macro_info = match self.sheet.find_macro(macro_id) {
                    Some(m) => (m.id, m.name.clone(), m.lhs.clone(), m.rhs.clone()),
                    None => continue,
                };
                let (mid, name, lhs, _rhs) = macro_info;
                let matches = macro_match::find_matches(&lhs, &self.sheet, region_id);
                if let Some(binding) = matches.into_iter().next() {
                    let macro_def = self.sheet.find_macro(mid).cloned().unwrap();
                    if let Some(result) = macro_match::apply_macro_to_sheet(
                        &macro_def,
                        &mut self.sheet,
                        region_id,
                        &binding,
                    ) {
                        report.macro_firings += 1;
                        self.log.push(DialogueEntry::MacroFired {
                            macro_id: mid,
                            name,
                            region: region_id,
                            nodes_removed: result.removed.len(),
                            nodes_inserted: result.inserted.len(),
                        });
                    }
                }
            }

            // ── Manual: drain the queue ───────────────────────────────────────
            while let Some(request) = self.queue.pop_front() {
                let (kind, result) = self.apply_request(request);
                if result.is_applied() {
                    report.manual_applied += 1;
                } else {
                    report.manual_denied += 1;
                }
                self.log_result(kind, &result);
            }

            report.passes += 1;

            // Fixpoint: no changes in this pass.
            if report.total_changes() == pass_changes_before {
                break;
            }
        }

        // ── Observe: mixed-mode double cuts at fixpoint ───────────────────────
        // Scan once after all passes complete. Each mixed-mode pair gets its own
        // Observation entry so the exact regions are traceable in the log.
        let mixed = find_mixed_mode_double_cuts(&self.sheet.root);
        report.mixed_mode_double_cuts = mixed.len();
        for (region_id, kind) in mixed {
            self.log.push(DialogueEntry::Observation { kind, region: region_id });
        }

        self.log.push(DialogueEntry::Fixpoint {
            auto_eliminations:      report.auto_eliminations,
            manual_processed:       report.manual_applied + report.manual_denied,
            mixed_mode_double_cuts: report.mixed_mode_double_cuts,
        });

        report
    }

    // ── Internal helpers ──────────────────────────────────────────────────────

    fn apply_request(&mut self, request: PermissionRequest) -> (PermissionKind, PermissionResult) {
        match request {
            PermissionRequest::Erase { node_id, region_id } => (
                PermissionKind::Erasure,
                permissions::erase(&mut self.sheet, node_id, region_id),
            ),
            PermissionRequest::Insert { node, region_id } => (
                PermissionKind::Insertion,
                permissions::insert(&mut self.sheet, node, region_id),
            ),
            PermissionRequest::Iterate { node_id, src, dst } => (
                PermissionKind::Iteration,
                permissions::iterate(&mut self.sheet, node_id, src, dst),
            ),
            PermissionRequest::DeIterate { node_id, region_id } => (
                PermissionKind::DeIteration,
                permissions::deiterate(&mut self.sheet, node_id, region_id),
            ),
            PermissionRequest::AddDoubleCut { region_id, mode } => (
                PermissionKind::AddDoubleCut,
                permissions::add_double_cut(&mut self.sheet, region_id, mode),
            ),
            PermissionRequest::RemoveDoubleCut { outer_region_id } => (
                PermissionKind::RemoveDoubleCut,
                permissions::remove_double_cut(&mut self.sheet, outer_region_id),
            ),
            PermissionRequest::ApplyRule { rule_name, region_id } => {
                use crate::dialogue::inference::InferenceRule;
                let fired = match rule_name.as_str() {
                    "modal-derivation" => {
                        rules::modal_derivation::ModalDerivationRule
                            .apply(&mut self.sheet, &mut self.log, region_id)
                    }
                    _ => false,
                };
                let result = if fired {
                    let tincture = self
                        .sheet
                        .find_region(region_id)
                        .map(|r| r.tincture)
                        .unwrap_or(Tincture::Argent);
                    PermissionResult::Applied { region: region_id, tincture }
                } else {
                    PermissionResult::Denied(DenialReason::RuleNotFound(rule_name))
                };
                (PermissionKind::ApplyRule, result)
            }
            PermissionRequest::ModalAffirmation { outer_region_id } => {
                use crate::semantics::modal_affirmation;
                let result = modal_affirmation::modal_affirmation(
                    &mut self.sheet,
                    &mut self.log,
                    outer_region_id,
                );
                let perm_result = match result {
                    Ok(_node_id) => {
                        let tincture = self
                            .sheet
                            .find_region(outer_region_id)
                            .map(|r| r.tincture)
                            .unwrap_or(Tincture::Argent);
                        PermissionResult::Applied { region: outer_region_id, tincture }
                    }
                    Err(e) => PermissionResult::Denied(
                        DenialReason::ModalAffirmationFailed(e.to_string()),
                    ),
                };
                (PermissionKind::ModalAffirmation, perm_result)
            }

            PermissionRequest::ApplyMacro { macro_id, region_id } => {
                // Look up the macro, find the first match in the region, apply it.
                let macro_info = self
                    .sheet
                    .find_macro(macro_id)
                    .map(|m| (m.id, m.name.clone(), m.lhs.clone(), m.rhs.clone(), m.tincture));

                let perm_result = match macro_info {
                    None => PermissionResult::Denied(DenialReason::MacroNotFound(macro_id)),
                    Some((mid, name, lhs, _rhs, tincture)) => {
                        let matches = macro_match::find_matches(&lhs, &self.sheet, region_id);
                        match matches.into_iter().next() {
                            None => PermissionResult::Denied(DenialReason::MacroNoMatchFound(
                                name.clone(),
                                region_id,
                            )),
                            Some(binding) => {
                                let macro_def = self.sheet.find_macro(mid).cloned().unwrap();
                                match macro_match::apply_macro_to_sheet(
                                    &macro_def,
                                    &mut self.sheet,
                                    region_id,
                                    &binding,
                                ) {
                                    None => PermissionResult::Denied(
                                        DenialReason::MacroNoMatchFound(name.clone(), region_id),
                                    ),
                                    Some(result) => {
                                        self.log.push(DialogueEntry::MacroFired {
                                            macro_id: mid,
                                            name,
                                            region: region_id,
                                            nodes_removed: result.removed.len(),
                                            nodes_inserted: result.inserted.len(),
                                        });
                                        PermissionResult::Applied { region: region_id, tincture }
                                    }
                                }
                            }
                        }
                    }
                };
                (PermissionKind::MacroApplication, perm_result)
            }
        }
    }

    fn log_result(&mut self, kind: PermissionKind, result: &PermissionResult) {
        let entry = match result {
            PermissionResult::Applied { region, tincture } => DialogueEntry::PermissionApplied {
                kind,
                region:   *region,
                tincture: *tincture,
            },
            PermissionResult::Denied(reason) => DialogueEntry::PermissionDenied {
                kind,
                reason: reason.clone(),
            },
        };
        self.log.push(entry);
    }
}

// ── Double-cut scanner ────────────────────────────────────────────────────────

/// Find all region IDs that are valid outer halves of a cancellable double cut.
///
/// A valid outer satisfies:
///   - Has a cut mode (is not the root).
///   - Has no nodes or edges of its own (nothing between the two cuts).
///   - Has exactly one child (the inner cut).
///   - The inner child has a cut mode.
///   - The two cut modes are the same (cancellable).
///
/// Mixed-mode pairs (Verso–Recto) are NOT included — they do not cancel.
fn find_double_cut_candidates(root: &Region) -> Vec<RegionId> {
    root.all_regions()
        .into_iter()
        .filter_map(|r| {
            let outer_mode = r.cut?; // root has None — excluded
            if !r.nodes.is_empty() || !r.edges.is_empty() {
                return None;
            }
            if r.children.len() != 1 {
                return None;
            }
            let inner_mode = r.children[0].cut?;
            if outer_mode.cancels_with(inner_mode) {
                Some(r.id)
            } else {
                None
            }
        })
        .collect()
}

/// Find all region IDs that are mixed-mode double-cut structures.
///
/// A mixed-mode pair satisfies the same structural conditions as a cancellable
/// double cut (outer has no nodes/edges, exactly one child, both have cuts)
/// but the two cut modes are *different* so they do not cancel.
///
///   `verso { recto { G } }` ≡ `◇_t(¬G)` — it is possible that not-G
///   `recto { verso { G } }` ≡ `□_t(G)`  — necessarily G
///
/// These are semantically meaningful and must not be touched until
/// Phase 7 provides the modal affirmation rewrite rules.
fn find_mixed_mode_double_cuts(root: &Region) -> Vec<(RegionId, ObservationKind)> {
    root.all_regions()
        .into_iter()
        .filter_map(|r| {
            let outer_mode = r.cut?;
            if !r.nodes.is_empty() || !r.edges.is_empty() {
                return None;
            }
            if r.children.len() != 1 {
                return None;
            }
            let inner_mode = r.children[0].cut?;
            if outer_mode.cancels_with(inner_mode) {
                return None; // same-mode — handled by double-cut elimination
            }
            let kind = match (outer_mode, inner_mode) {
                (CutMode::Verso, CutMode::Recto) => ObservationKind::MixedVersoRecto,
                (CutMode::Recto, CutMode::Verso) => ObservationKind::MixedRectoVerso,
                _ => unreachable!("only two cut modes exist"),
            };
            Some((r.id, kind))
        })
        .collect()
}

// ── Graphist error ────────────────────────────────────────────────────────────

#[derive(Debug, thiserror::Error)]
pub enum GraphistError {
    #[error("region {0:?} not found — cannot inscribe onto a non-existent region")]
    RegionNotFound(RegionId),
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::sheet::{Node, PhemicSheet};
    use crate::core::tincture::Tincture;
    use crate::dialogue::{log::PermissionKind, permissions::DenialReason};

    fn engine() -> PropagationEngine {
        PropagationEngine::new(PhemicSheet::assertion())
    }

    // ── Graphist inscriptions ─────────────────────────────────────────────────

    #[test]
    fn graphist_inscribe_logs_inscription() {
        let mut e = engine();
        let root_id = e.sheet.root.id;
        let node = Node::value("socrates");
        e.graphist_inscribe(node, root_id).unwrap();

        assert_eq!(e.log.inscription_count(), 1);
        assert_eq!(e.sheet.root.nodes.len(), 1);
    }

    #[test]
    fn graphist_add_region_logs_and_returns_id() {
        let mut e = engine();
        let root_id = e.sheet.root.id;
        let rid = e
            .graphist_add_region(Tincture::Azure, CutMode::Verso, root_id)
            .unwrap();

        assert!(e.sheet.find_region(rid).is_some());
        assert_eq!(e.sheet.root.children.len(), 1);
    }

    // ── Interpreter requests ──────────────────────────────────────────────────

    #[test]
    fn interpreter_request_applied_is_logged() {
        let mut e = engine();
        let root_id = e.sheet.root.id;

        // Build: root (even) → child (odd, Azure)
        let child_id = e
            .graphist_add_region(Tincture::Azure, CutMode::Verso, root_id)
            .unwrap();

        let node = Node::predicate("wise");
        let result = e.interpreter_request(PermissionRequest::Insert {
            node,
            region_id: child_id,
        });

        assert!(result.is_applied());
        assert_eq!(e.log.applied_count(), 1);
        assert_eq!(e.log.denied_count(), 0);
    }

    #[test]
    fn interpreter_request_denied_is_logged() {
        let mut e = engine();
        let root_id = e.sheet.root.id;

        // Insertion into even-depth root should be denied.
        let node = Node::value("thing");
        let result = e.interpreter_request(PermissionRequest::Insert {
            node,
            region_id: root_id,
        });

        assert!(result.is_denied());
        assert_eq!(e.log.applied_count(), 0);
        assert_eq!(e.log.denied_count(), 1);
        assert!(matches!(e.log.denials()[0], DenialReason::NotOddlyEnclosed { .. }));
    }

    // ── Fixpoint: auto double-cut elimination ─────────────────────────────────

    #[test]
    fn run_to_fixpoint_eliminates_double_cut_automatically() {
        let mut e = engine();
        let root_id = e.sheet.root.id;
        let node = Node::value("it-rains");
        let nid = e.graphist_inscribe(node, root_id).unwrap();

        // Manually add a double cut (this is a Graphist operation —
        // wrapping existing content in a double cut is a valid inscription).
        let outer_id = e
            .graphist_add_region(Tincture::Argent, CutMode::Recto, root_id)
            .unwrap();
        let inner_id = e
            .graphist_add_region(Tincture::Argent, CutMode::Recto, outer_id)
            .unwrap();
        // Move the node into the inner cut.
        let n = e.sheet.root.remove_node_direct(nid).unwrap();
        e.sheet.find_region_mut(inner_id).unwrap().insert_node(n);

        // outer has no nodes/edges; inner has the node.
        // outer-Recto→inner-Recto = cancellable double cut.
        let report = e.run_to_fixpoint();

        assert_eq!(report.auto_eliminations, 1);
        // After elimination, node should be back at root level.
        assert!(e.sheet.root.nodes.iter().any(|n| n.id == nid));
        assert!(e.sheet.root.children.is_empty());
    }

    #[test]
    fn mixed_mode_double_cut_is_not_auto_eliminated() {
        let mut e = engine();
        let root_id = e.sheet.root.id;

        // outer=Verso, inner=Recto — mixed mode, does not cancel.
        let outer_id = e
            .graphist_add_region(Tincture::Argent, CutMode::Verso, root_id)
            .unwrap();
        e.graphist_add_region(Tincture::Argent, CutMode::Recto, outer_id)
            .unwrap();

        let report = e.run_to_fixpoint();

        // No auto-elimination — mixed cuts are modal affirmations, not double negations.
        assert_eq!(report.auto_eliminations, 0);
        assert_eq!(e.sheet.root.children.len(), 1); // outer still there
    }

    // ── Queued requests ───────────────────────────────────────────────────────

    #[test]
    fn queued_requests_processed_in_fixpoint() {
        let mut e = engine();
        let root_id = e.sheet.root.id;
        let child_id = e
            .graphist_add_region(Tincture::Azure, CutMode::Verso, root_id)
            .unwrap();

        // Queue an insertion into the odd-depth child.
        let node = Node::predicate("possible");
        e.interpreter_enqueue(PermissionRequest::Insert { node, region_id: child_id });

        let report = e.run_to_fixpoint();

        assert_eq!(report.manual_applied, 1);
        assert_eq!(report.manual_denied, 0);
        assert_eq!(e.sheet.find_region(child_id).unwrap().nodes.len(), 1);
    }

    // ── Log faithfulness ──────────────────────────────────────────────────────

    #[test]
    fn log_records_applied_kinds_in_order() {
        let mut e = engine();
        let root_id = e.sheet.root.id;
        let child_id = e
            .graphist_add_region(Tincture::Azure, CutMode::Verso, root_id)
            .unwrap();

        // Insert, then try an illegal erasure from odd depth.
        let node = Node::predicate("wise");
        let nid = node.id;
        e.interpreter_request(PermissionRequest::Insert { node, region_id: child_id });
        e.interpreter_request(PermissionRequest::Erase { node_id: nid, region_id: child_id });

        let kinds = e.log.applied_kinds();
        assert_eq!(kinds, vec![PermissionKind::Insertion]);
        assert_eq!(e.log.denied_count(), 1);
    }

    // ── Full example: "It does not rain" (Fig. 4 / Fig. 5 in Roberts) ─────────
    //
    // Graph: recto_cut { will_rain }
    // Assertion sheet → recto cut at root → "will_rain" inscribed inside.
    // This asserts "it does not rain."

    #[test]
    fn fig5_it_does_not_rain() {
        let mut e = engine();
        let root_id = e.sheet.root.id;

        let cut_region_id = e
            .graphist_add_region(Tincture::Argent, CutMode::Recto, root_id)
            .unwrap();

        let will_rain = Node::predicate("will_rain");
        e.graphist_inscribe(will_rain, cut_region_id).unwrap();

        // The graph is: sheet(argent) { recto_cut { will_rain } }
        // Reading: "it is not the case that it will rain."
        assert_eq!(e.sheet.root.children.len(), 1);
        assert_eq!(e.sheet.root.children[0].cut, Some(CutMode::Recto));
        assert_eq!(e.sheet.root.children[0].nodes[0].label, "will_rain");
        assert_eq!(e.log.inscription_count(), 1);
    }

    // ── Full example: "It is possible that it will rain" (Fig. 6 in Roberts) ──
    //
    // Graph: azure-tinctured region on the assertion sheet containing "will_rain".
    // Reading: "there is a logically possible scenario in which it will rain."

    #[test]
    fn fig6_it_is_possible_that_it_will_rain() {
        let mut e = engine();
        let root_id = e.sheet.root.id;

        // Inscribe a color region on the assertion sheet.
        let azure_region_id = e
            .graphist_add_region(Tincture::Azure, CutMode::Verso, root_id)
            .unwrap();

        let will_rain = Node::predicate("will_rain");
        e.graphist_inscribe(will_rain, azure_region_id).unwrap();

        let region = e.sheet.find_region(azure_region_id).unwrap();
        assert_eq!(region.tincture, Tincture::Azure);
        assert_eq!(region.nodes[0].label, "will_rain");

        // Run to fixpoint — no double cuts, nothing changes.
        let report = e.run_to_fixpoint();
        assert_eq!(report.auto_eliminations, 0);
    }
}
