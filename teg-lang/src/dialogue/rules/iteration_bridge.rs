/// The IterationBridgeRule scans for Fur-class regions that have nodes but
/// no Color-class reference edges. These are "stranded necessities" — nodes
/// that are necessary but have no corresponding possibility claim.
///
/// The rule only logs an observation; it does NOT modify the sheet.
/// Think of it as a lint rule that runs at fixpoint.
use crate::core::sheet::{PhemicSheet, RegionId};
use crate::dialogue::inference::InferenceRule;
use crate::dialogue::log::DialogueLog;

pub struct IterationBridgeRule;

impl InferenceRule for IterationBridgeRule {
    fn name(&self) -> &'static str {
        "iteration-bridge-audit"
    }

    fn scan(&self, sheet: &PhemicSheet) -> Vec<RegionId> {
        use crate::core::tincture::TinctureClass;
        sheet
            .root
            .all_regions()
            .into_iter()
            .filter(|r| r.tincture.class() == TinctureClass::Fur && !r.nodes.is_empty())
            .filter(|r| {
                // Check: does any node in this region have a reference edge
                // from/to a Color-class region?
                let region_node_ids: std::collections::HashSet<_> =
                    r.nodes.iter().map(|n| n.id).collect();
                !sheet.cross_edges.iter().any(|e| {
                    (region_node_ids.contains(&e.tgt)
                        && e.src_tincture.class() == TinctureClass::Color)
                        || (region_node_ids.contains(&e.src)
                            && e.tgt_tincture.class() == TinctureClass::Color)
                })
            })
            .map(|r| r.id)
            .collect()
    }

    fn apply(
        &self,
        _sheet: &mut PhemicSheet,
        log: &mut DialogueLog,
        region: RegionId,
    ) -> bool {
        use crate::dialogue::log::{DialogueEntry, ObservationKind};
        log.push(DialogueEntry::Observation {
            kind: ObservationKind::StrandedNecessity,
            region,
        });
        false // does not modify the sheet
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::cut::CutMode;
    use crate::core::sheet::{Node, PhemicSheet, Region};
    use crate::core::tincture::Tincture;
    use crate::dialogue::engine::PropagationEngine;
    use crate::dialogue::inference::InferenceRule;
    use crate::dialogue::log::{DialogueEntry, ObservationKind};

    #[test]
    fn stranded_necessity_detected() {
        // Fur region with a node but no Color ref edges → rule fires
        let mut sheet = PhemicSheet::assertion();
        let fur_region = Region::new(Tincture::Ermine, CutMode::Verso);
        let fur_id = sheet.root.insert_child(fur_region);
        if let Some(r) = sheet.find_region_mut(fur_id) {
            r.insert_node(Node::value("necessary_p"));
        }
        let rule = IterationBridgeRule;
        let candidates = rule.scan(&sheet);
        assert!(candidates.contains(&fur_id));
    }

    #[test]
    fn no_stranded_necessity_with_bridge() {
        // Fur region with a node AND a Color ref edge → rule does not flag it
        let mut sheet = PhemicSheet::assertion();
        let fur_region = Region::new(Tincture::Ermine, CutMode::Verso);
        let fur_id = sheet.root.insert_child(fur_region);
        let fur_node = Node::value("necessary_p");
        let fur_node_id = fur_node.id;
        sheet.find_region_mut(fur_id).unwrap().insert_node(fur_node);

        let color_region = Region::new(Tincture::Azure, CutMode::Verso);
        let color_id = sheet.root.insert_child(color_region);
        let poss_node = Node::value("possible_p");
        let poss_id = poss_node.id;
        sheet.find_region_mut(color_id).unwrap().insert_node(poss_node);

        // Add ref edge: Color → Fur
        sheet
            .add_reference(poss_id, Tincture::Azure, fur_node_id, Tincture::Ermine)
            .unwrap();

        let rule = IterationBridgeRule;
        let candidates = rule.scan(&sheet);
        assert!(!candidates.contains(&fur_id));
    }

    #[test]
    fn stranded_necessity_logged_in_fixpoint() {
        let mut sheet = PhemicSheet::assertion();
        let fur_region = Region::new(Tincture::Ermine, CutMode::Verso);
        let fur_id = sheet.root.insert_child(fur_region);
        sheet
            .find_region_mut(fur_id)
            .unwrap()
            .insert_node(Node::value("p"));
        let mut engine = PropagationEngine::new(sheet);
        engine.run_to_fixpoint();
        // The Observation::StrandedNecessity should be in the log
        let obs: Vec<_> = engine
            .log
            .entries()
            .iter()
            .filter_map(|e| match e {
                DialogueEntry::Observation {
                    kind: ObservationKind::StrandedNecessity,
                    region,
                } => Some(region),
                _ => None,
            })
            .collect();
        assert!(!obs.is_empty(), "expected StrandedNecessity observation in log");
    }
}
