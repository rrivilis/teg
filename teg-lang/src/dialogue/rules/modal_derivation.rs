/// The ModalDerivationRule implements □P → ◇P.
///
/// It scans for nodes in Fur (necessity) regions that have a reference edge
/// connecting them to a Metal (actuality) region. For each such node, it can
/// auto-derive the corresponding Color (possibility) node by:
///   1. Creating a new node with the same label in an adjacent Azure region
///      (as a child of the Metal region's parent).
///   2. Adding a Color→Fur reference edge.
///
/// This rule is NOT auto-applied. Its `scan` finds opportunities; `apply` is
/// called only via an explicit `PermissionRequest::ApplyRule`.
use crate::core::cut::CutMode;
use crate::core::sheet::{Node, PhemicSheet, RegionId};
use crate::core::tincture::Tincture;
use crate::dialogue::inference::InferenceRule;
use crate::dialogue::log::{DialogueEntry, DialogueLog};

pub struct ModalDerivationRule;

impl InferenceRule for ModalDerivationRule {
    fn name(&self) -> &'static str {
        "modal-derivation"
    }

    fn scan(&self, sheet: &PhemicSheet) -> Vec<RegionId> {
        use crate::core::tincture::TinctureClass;
        // Find Metal regions connected via ref edge to Fur regions.
        // These are candidates for □P → ◇P derivation.
        sheet
            .root
            .all_regions()
            .into_iter()
            .filter(|r| r.tincture.class() == TinctureClass::Metal && !r.nodes.is_empty())
            .filter(|r| {
                let node_ids: std::collections::HashSet<_> =
                    r.nodes.iter().map(|n| n.id).collect();
                sheet.cross_edges.iter().any(|e| {
                    node_ids.contains(&e.src)
                        && e.tgt_tincture.class() == TinctureClass::Fur
                })
            })
            .map(|r| r.id)
            .collect()
    }

    fn apply(
        &self,
        sheet: &mut PhemicSheet,
        log: &mut DialogueLog,
        region_id: RegionId,
    ) -> bool {
        use crate::core::tincture::TinctureClass;

        // Find the parent of region_id.
        // We walk the tree to find which region has region_id as a child.
        let parent_id = {
            let all = sheet.root.all_regions_with_depth();
            all.into_iter()
                .find(|(r, _)| r.children.iter().any(|c| c.id == region_id))
                .map(|(r, _)| r.id)
        };
        let parent_id = match parent_id {
            Some(id) => id,
            // region_id is the root — use root itself as parent
            None => sheet.root.id,
        };

        // Collect the node+label pairs in the Metal region that have Fur ref edges,
        // together with the Fur node IDs they point to.
        // We must do this before mutating the sheet.
        // Tuple: (label, fur_node_id, fur_tincture)
        let node_and_fur_pairs: Vec<(String, crate::core::sheet::NodeId, Tincture)> = {
            let region = match sheet.find_region(region_id) {
                Some(r) => r,
                None => return false,
            };
            let metal_node_ids: std::collections::HashSet<_> =
                region.nodes.iter().map(|n| n.id).collect();

            sheet
                .cross_edges
                .iter()
                .filter(|e| {
                    metal_node_ids.contains(&e.src)
                        && e.tgt_tincture.class() == TinctureClass::Fur
                })
                .filter_map(|e| {
                    let label = region
                        .nodes
                        .iter()
                        .find(|n| n.id == e.src)
                        .map(|n| n.label.clone())?;
                    // Collect: (label, fur_node_id, fur_tincture)
                    Some((label, e.tgt, e.tgt_tincture))
                })
                .collect()
        };

        if node_and_fur_pairs.is_empty() {
            return false;
        }

        // Add a new Azure child region under the parent.
        let azure_region = crate::core::sheet::Region::new(Tincture::Azure, CutMode::Verso);
        let azure_id = azure_region.id;
        if let Some(parent) = sheet.find_region_mut(parent_id) {
            parent.insert_child(azure_region);
        } else {
            return false;
        }

        // Add possibility nodes and ref edges.
        for (label, fur_node_id, fur_tincture) in &node_and_fur_pairs {
            let possibility_node = Node::value(label.as_str());
            let poss_id = possibility_node.id;
            if let Some(azure) = sheet.find_region_mut(azure_id) {
                azure.insert_node(possibility_node);
            }
            // Add Color→Fur ref edge: possibility→necessity
            let _ = sheet.add_reference(poss_id, Tincture::Azure, *fur_node_id, *fur_tincture);
        }

        log.push(DialogueEntry::InferenceFired {
            rule_name: self.name(),
            regions:   vec![region_id, azure_id],
        });
        true
    }
}
