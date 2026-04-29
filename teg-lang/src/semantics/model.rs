use std::collections::HashMap;
use crate::core::sheet::{PhemicSheet, Region};
use crate::core::tincture::Tincture;
use crate::semantics::domains::Domain;
use crate::semantics::frame::{AccessibilityFrame, WorldId};

/// Semantic evaluation of a Phemic sheet against an accessibility frame.
///
/// Implements the denotation function ⟦·⟧_t parameterized by tincture and world,
/// as defined in DESIGN.md Part III.
///
/// Evaluation is purely recursive over the region tree. The evaluator and the
/// renderer traverse the same tree structure — both express "the sheet IS the
/// program."
pub struct SemanticModel<'a> {
    pub sheet:  &'a PhemicSheet,
    pub frame:  &'a AccessibilityFrame,
    domains:    HashMap<Tincture, Domain>,
}

impl<'a> SemanticModel<'a> {
    pub fn new(sheet: &'a PhemicSheet, frame: &'a AccessibilityFrame) -> Self {
        Self {
            sheet,
            frame,
            domains: HashMap::new(),
        }
    }

    /// Assert that a node label holds at a world in a given tincture domain.
    pub fn assert_at(&mut self, label: &str, tincture: Tincture, world: WorldId) {
        self.domains
            .entry(tincture)
            .or_insert_with(|| Domain::new(tincture))
            .assert_true(label, world);
    }

    /// Look up whether a label holds at a world in a tincture domain.
    pub fn holds(&self, label: &str, tincture: Tincture, world: WorldId) -> bool {
        self.domains
            .get(&tincture)
            .map(|d| d.holds(label, world))
            .unwrap_or(false)
    }

    /// Evaluate whether a region holds at a given world.
    ///
    /// Denotation rules:
    ///   ⟦region with nodes⟧_t(w)    = ∀ node n in region: holds(n.label, t, w)
    ///   ⟦recto_cut { G }⟧_t(w)     = ¬ ⟦G⟧_t(w)
    ///   ⟦verso_cut { G }⟧_t(w)     = ¬ ∃v accessible via t from w: ⟦G⟧_t(v)
    ///                               = ∀v acc. via t: ¬ ⟦G⟧_t(v)
    ///                               = □_t(¬G) at w   [reading: "G is impossible"]
    pub fn eval_region(&self, region: &Region, world: WorldId) -> bool {
        use crate::core::cut::CutMode;

        // Evaluate nodes: all nodes in this region must hold at w
        let nodes_hold = region
            .nodes
            .iter()
            .all(|n| self.holds(&n.label, region.tincture, world));
        if !nodes_hold {
            return false;
        }

        // Evaluate children
        region.children.iter().all(|child| {
            match child.cut {
                None => self.eval_region(child, world),

                Some(CutMode::Recto) => {
                    // Factual negation: the child graph must NOT hold at w
                    !self.eval_region(child, world)
                }

                Some(CutMode::Verso) => {
                    // Modal negation: there must be NO accessible world where
                    // the child graph holds.
                    let accessible_worlds: Vec<WorldId> =
                        self.frame.accessible_from(child.tincture, world).collect();
                    if accessible_worlds.is_empty() {
                        // Vacuously true: no accessible worlds → necessity holds
                        true
                    } else {
                        accessible_worlds
                            .iter()
                            .all(|&v| !self.eval_region(child, v))
                    }
                }
            }
        })
    }

    /// Evaluate the full sheet at a given world.
    pub fn eval_sheet(&self, world: WorldId) -> bool {
        self.eval_region(&self.sheet.root, world)
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::cut::CutMode;
    use crate::core::sheet::{Node, PhemicSheet, Region};
    use crate::core::tincture::Tincture;
    use crate::semantics::frame::{AccessibilityFrame, WorldId};

    #[test]
    fn empty_sheet_is_true_at_any_world() {
        let sheet = PhemicSheet::assertion();
        let frame = AccessibilityFrame::minimal();
        let model = SemanticModel::new(&sheet, &frame);
        assert!(model.eval_sheet(WorldId(0)));
    }

    #[test]
    fn recto_cut_negates() {
        // Sheet: recto_cut { node "p" }
        // With p=false at world 0 → the recto cut asserts NOT p → true
        let mut sheet = PhemicSheet::assertion();
        let recto = Region::new(Tincture::Argent, CutMode::Recto);
        let recto_id = sheet.root.insert_child(recto);
        sheet
            .find_region_mut(recto_id)
            .unwrap()
            .insert_node(Node::value("p"));

        let frame = AccessibilityFrame::minimal();
        let model = SemanticModel::new(&sheet, &frame);
        // p is not asserted true at world 0 → recto_cut { p } = ¬p = true
        assert!(model.eval_sheet(WorldId(0)));
    }

    #[test]
    fn recto_cut_is_false_when_content_holds() {
        let mut sheet = PhemicSheet::assertion();
        let recto = Region::new(Tincture::Argent, CutMode::Recto);
        let recto_id = sheet.root.insert_child(recto);
        sheet
            .find_region_mut(recto_id)
            .unwrap()
            .insert_node(Node::value("p"));

        let frame = AccessibilityFrame::minimal();
        let mut model = SemanticModel::new(&sheet, &frame);
        model.assert_at("p", Tincture::Argent, WorldId(0));
        // p is true at world 0 → recto_cut { p } = ¬p = false
        assert!(!model.eval_sheet(WorldId(0)));
    }

    #[test]
    fn verso_cut_vacuously_true_with_no_accessible_worlds() {
        let mut sheet = PhemicSheet::assertion();
        let verso = Region::new(Tincture::Azure, CutMode::Verso);
        let verso_id = sheet.root.insert_child(verso);
        sheet
            .find_region_mut(verso_id)
            .unwrap()
            .insert_node(Node::value("p"));

        // Frame with NO accessible worlds from world 0 in Azure
        let frame = AccessibilityFrame::new();
        let mut model = SemanticModel::new(&sheet, &frame);
        model.assert_at("p", Tincture::Azure, WorldId(1));
        // Verso cut = □_t(¬p). With no accessible worlds: vacuously true.
        assert!(model.eval_sheet(WorldId(0)));
    }

    #[test]
    fn verso_cut_false_when_accessible_world_makes_content_true() {
        let mut sheet = PhemicSheet::assertion();
        let verso = Region::new(Tincture::Azure, CutMode::Verso);
        let verso_id = sheet.root.insert_child(verso);
        sheet
            .find_region_mut(verso_id)
            .unwrap()
            .insert_node(Node::value("p"));

        let mut frame = AccessibilityFrame::new();
        frame.add_world(Tincture::Azure, WorldId(1));
        frame.add_access(Tincture::Azure, WorldId(0), WorldId(1));

        let mut model = SemanticModel::new(&sheet, &frame);
        model.assert_at("p", Tincture::Azure, WorldId(1));
        // p is true at accessible world 1 → verso_cut { p } = "impossible p" = false
        assert!(!model.eval_sheet(WorldId(0)));
    }
}
