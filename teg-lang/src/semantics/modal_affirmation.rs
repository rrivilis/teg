use crate::core::cut::CutMode;
use crate::core::sheet::{Node, NodeId, NodeKind, PhemicSheet, RegionId};
use crate::core::tincture::Tincture;
use crate::dialogue::log::{DialogueEntry, DialogueLog};

/// The ModalAffirmation operation rewrites a mixed-mode double-cut structure
/// into an explicit modal node that makes the necessity reading visible.
///
/// Input structure: `recto_cut { verso_cut { G } }` ≡ □_t(G)
///
/// The operation:
/// 1. Validates the structure is a true mixed-mode pair (recto outer, verso inner).
/// 2. Removes the two wrapper regions.
/// 3. Inserts a `Modal` node labelled "□_t(label)" in the parent region.
///
/// This is a Graphist-licensed operation (inscription, not permission) because
/// it adds structure (the modal node) while removing implicit structure (the cuts).
/// The modal node is purely a display artefact: it does not change the formal
/// content of the graph (the equivalence is definitional), but it makes the
/// reading explicit in the visual representation.
#[derive(Debug, thiserror::Error)]
pub enum ModalAffirmationError {
    #[error("outer region {0:?} not found")]
    OuterNotFound(RegionId),
    #[error("not a mixed-mode double-cut: outer region has nodes or edges")]
    HasContentBetweenCuts,
    #[error("not a mixed-mode double-cut: outer region does not have exactly one child")]
    WrongChildCount,
    #[error("outer region has no cut mode (is the root)")]
    NoCutMode,
    #[error("wrong outer cut mode: expected Recto for □_t(G) form, found Verso")]
    WrongOuterMode,
    #[error("inner region has no cut mode")]
    InnerNoCutMode,
    #[error("inner cut mode is not Verso: cannot form □_t(G)")]
    WrongInnerMode,
    #[error("parent region not found")]
    ParentNotFound,
}

pub fn modal_affirmation(
    sheet:    &mut PhemicSheet,
    log:      &mut DialogueLog,
    outer_id: RegionId,
) -> Result<NodeId, ModalAffirmationError> {
    // --- Validate the structure and collect needed data ---
    let (_inner_id, inner_tincture, content_label) = {
        let outer = sheet
            .find_region(outer_id)
            .ok_or(ModalAffirmationError::OuterNotFound(outer_id))?;

        if outer.cut.is_none() {
            return Err(ModalAffirmationError::NoCutMode);
        }
        if outer.cut != Some(CutMode::Recto) {
            return Err(ModalAffirmationError::WrongOuterMode);
        }
        if !outer.nodes.is_empty() || !outer.edges.is_empty() {
            return Err(ModalAffirmationError::HasContentBetweenCuts);
        }
        if outer.children.len() != 1 {
            return Err(ModalAffirmationError::WrongChildCount);
        }
        let inner = &outer.children[0];
        if inner.cut.is_none() {
            return Err(ModalAffirmationError::InnerNoCutMode);
        }
        if inner.cut != Some(CutMode::Verso) {
            return Err(ModalAffirmationError::WrongInnerMode);
        }
        let label = if inner.nodes.is_empty() {
            "G".to_string()
        } else {
            inner
                .nodes
                .iter()
                .map(|n| n.label.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        };
        (inner.id, inner.tincture, label)
    };

    // --- Find parent of outer_id ---
    let parent_id = sheet
        .root
        .all_regions_with_depth()
        .into_iter()
        .find(|(r, _)| r.children.iter().any(|c| c.id == outer_id))
        .map(|(r, _)| r.id)
        .ok_or(ModalAffirmationError::ParentNotFound)?;

    // --- Build modal node label ---
    let tincture_abbrev = match inner_tincture {
        Tincture::Azure   => "azure",
        Tincture::Ermine  => "ermine",
        Tincture::Vair    => "vair",
        _                 => "t",
    };
    let modal_label = format!("□_{}({})", tincture_abbrev, content_label);

    // --- Remove the outer cut region from the parent ---
    let parent = sheet
        .find_region_mut(parent_id)
        .ok_or(ModalAffirmationError::ParentNotFound)?;
    parent.children.retain(|c| c.id != outer_id);

    // --- Insert a Modal node into the parent ---
    let modal_node = Node::new(NodeKind::Modal, modal_label);
    let modal_id = modal_node.id;
    parent.insert_node(modal_node);

    // --- Log ---
    log.push(DialogueEntry::ModalAffirmation {
        outer_region: outer_id,
        tincture:     inner_tincture,
        node_id:      modal_id,
    });

    Ok(modal_id)
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::cut::CutMode;
    use crate::core::sheet::{Node, PhemicSheet, Region};
    use crate::core::tincture::Tincture;
    use crate::dialogue::log::DialogueLog;

    fn make_recto_verso_sheet() -> (PhemicSheet, RegionId) {
        let mut sheet = PhemicSheet::assertion();
        let outer = Region::new(Tincture::Argent, CutMode::Recto);
        let outer_id = sheet.root.insert_child(outer);
        let inner = Region::new(Tincture::Azure, CutMode::Verso);
        let inner_id = inner.id;
        sheet
            .find_region_mut(outer_id)
            .unwrap()
            .insert_child(inner);
        sheet
            .find_region_mut(inner_id)
            .unwrap()
            .insert_node(Node::value("p"));
        (sheet, outer_id)
    }

    #[test]
    fn modal_affirmation_succeeds_on_recto_verso() {
        let (mut sheet, outer_id) = make_recto_verso_sheet();
        let mut log = DialogueLog::new();
        let result = modal_affirmation(&mut sheet, &mut log, outer_id);
        assert!(result.is_ok(), "modal affirmation should succeed: {:?}", result);
    }

    #[test]
    fn modal_affirmation_inserts_modal_node_in_root() {
        let (mut sheet, outer_id) = make_recto_verso_sheet();
        let mut log = DialogueLog::new();
        let _modal_id = modal_affirmation(&mut sheet, &mut log, outer_id).unwrap();
        // The root should now contain a Modal node
        let has_modal = sheet
            .root
            .nodes
            .iter()
            .any(|n| matches!(n.kind, NodeKind::Modal));
        assert!(has_modal, "root should have a Modal node after affirmation");
    }

    #[test]
    fn modal_affirmation_removes_outer_region() {
        let (mut sheet, outer_id) = make_recto_verso_sheet();
        let mut log = DialogueLog::new();
        modal_affirmation(&mut sheet, &mut log, outer_id).unwrap();
        // The outer recto region should be gone
        assert!(sheet.find_region(outer_id).is_none());
    }

    #[test]
    fn modal_affirmation_logs_entry() {
        let (mut sheet, outer_id) = make_recto_verso_sheet();
        let mut log = DialogueLog::new();
        modal_affirmation(&mut sheet, &mut log, outer_id).unwrap();
        assert_eq!(log.modal_affirmation_count(), 1);
    }

    #[test]
    fn modal_affirmation_fails_on_same_mode_double_cut() {
        let mut sheet = PhemicSheet::assertion();
        let outer = Region::new(Tincture::Argent, CutMode::Verso);
        let outer_id = sheet.root.insert_child(outer);
        let inner = Region::new(Tincture::Argent, CutMode::Verso);
        sheet
            .find_region_mut(outer_id)
            .unwrap()
            .insert_child(inner);
        let mut log = DialogueLog::new();
        let result = modal_affirmation(&mut sheet, &mut log, outer_id);
        assert!(result.is_err());
    }
}
