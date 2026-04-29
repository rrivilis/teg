/// The ten heraldic tinctures. Three classes: Metals, Colors, Furs.
///
/// A node inscribed in a region inherits the tincture of that region.
/// The tincture determines the ontological domain the node belongs to —
/// no annotation on the node itself, only ambient context.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tincture {
    // Metals — actuality, existing fact
    Argent, // Blank white — default, ordinary actuality
    Or,     // Gold — actuality in a special indexed or named sense

    // Colors — possibility, ranging from logical to agent-relative
    Azure,   // Horizontal lines — logical possibility
    Sable,   // Dense crosshatch — epistemic possibility (not known false)
    Gules,   // Vertical lines — metaphysical/objective possibility
    Purpure, // Diagonal lines — ability (agent-relative possibility)
    Vert,    // Alt-diagonal lines — interrogative (under investigation)

    // Furs — necessity / destination
    Vair,               // Bell pattern — commanded (deontic necessity)
    PotentCounterPotent, // T-shape pattern — compelled (physical/causal necessity)
    Ermine,             // Spot pattern — rationally necessitated (logical necessity)
}

/// The three ontological classes in strict order: Metal < Color < Fur.
///
/// This ordering governs:
/// - Which direction reference edges are valid without annotation
/// - The evaluation stratum order in the propagation engine (Metal first)
/// - The hierarchical reading: actuality → possibility → necessity
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TinctureClass {
    Metal = 0,
    Color = 1,
    Fur   = 2,
}

impl Tincture {
    pub fn class(self) -> TinctureClass {
        match self {
            Tincture::Argent | Tincture::Or => TinctureClass::Metal,
            Tincture::Azure
            | Tincture::Sable
            | Tincture::Gules
            | Tincture::Purpure
            | Tincture::Vert => TinctureClass::Color,
            Tincture::Vair
            | Tincture::PotentCounterPotent
            | Tincture::Ermine => TinctureClass::Fur,
        }
    }

    /// Whether a cross-region edge from `self` to `other` is structurally valid.
    ///
    /// Canonical direction is upward in the hierarchy (Metal → Color → Fur).
    /// Downward crossings are Invalid: they would collapse ontological distance
    /// — a necessity cannot simply reference a contingent actuality without
    /// the modal layer being accounted for.
    pub fn can_reference(self, other: Tincture) -> CrossingValidity {
        use TinctureClass::*;
        match (self.class(), other.class()) {
            (a, b) if a == b  => CrossingValidity::IntraRegion,
            (Metal, Color)    => CrossingValidity::Valid,
            (Color, Fur)      => CrossingValidity::Valid,
            // Skip-level: actual → necessary, bypassing the modal layer.
            // Structurally allowed but requires explicit Graphist annotation.
            (Metal, Fur)      => CrossingValidity::RequiresAnnotation,
            // Downward crossings: type error.
            _                 => CrossingValidity::Invalid,
        }
    }
}

/// The validity of a cross-region reference edge from one tincture to another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrossingValidity {
    /// Same tincture class — not a reference edge, just an identity or dependency line.
    IntraRegion,
    /// Canonical upward crossing: Metal→Color or Color→Fur.
    Valid,
    /// Skip-level crossing: Metal→Fur. Structurally allowed, requires annotation.
    RequiresAnnotation,
    /// Downward crossing: rejected. Would violate the ontological hierarchy.
    Invalid,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tincture_classes_are_correct() {
        assert_eq!(Tincture::Argent.class(), TinctureClass::Metal);
        assert_eq!(Tincture::Or.class(), TinctureClass::Metal);
        assert_eq!(Tincture::Azure.class(), TinctureClass::Color);
        assert_eq!(Tincture::Sable.class(), TinctureClass::Color);
        assert_eq!(Tincture::Gules.class(), TinctureClass::Color);
        assert_eq!(Tincture::Purpure.class(), TinctureClass::Color);
        assert_eq!(Tincture::Vert.class(), TinctureClass::Color);
        assert_eq!(Tincture::Vair.class(), TinctureClass::Fur);
        assert_eq!(Tincture::PotentCounterPotent.class(), TinctureClass::Fur);
        assert_eq!(Tincture::Ermine.class(), TinctureClass::Fur);
    }

    #[test]
    fn class_ordering_is_metal_color_fur() {
        assert!(TinctureClass::Metal < TinctureClass::Color);
        assert!(TinctureClass::Color < TinctureClass::Fur);
        assert!(TinctureClass::Metal < TinctureClass::Fur);
    }

    #[test]
    fn canonical_crossings_are_valid() {
        assert_eq!(Tincture::Argent.can_reference(Tincture::Azure), CrossingValidity::Valid);
        assert_eq!(Tincture::Or.can_reference(Tincture::Gules), CrossingValidity::Valid);
        assert_eq!(Tincture::Azure.can_reference(Tincture::Vair), CrossingValidity::Valid);
        assert_eq!(Tincture::Sable.can_reference(Tincture::Ermine), CrossingValidity::Valid);
    }

    #[test]
    fn skip_level_crossing_requires_annotation() {
        assert_eq!(
            Tincture::Argent.can_reference(Tincture::Ermine),
            CrossingValidity::RequiresAnnotation
        );
        assert_eq!(
            Tincture::Or.can_reference(Tincture::Vair),
            CrossingValidity::RequiresAnnotation
        );
    }

    #[test]
    fn downward_crossings_are_invalid() {
        assert_eq!(Tincture::Azure.can_reference(Tincture::Argent), CrossingValidity::Invalid);
        assert_eq!(Tincture::Vair.can_reference(Tincture::Azure), CrossingValidity::Invalid);
        assert_eq!(Tincture::Ermine.can_reference(Tincture::Or), CrossingValidity::Invalid);
    }

    #[test]
    fn same_class_is_intra_region() {
        assert_eq!(Tincture::Argent.can_reference(Tincture::Or), CrossingValidity::IntraRegion);
        assert_eq!(Tincture::Azure.can_reference(Tincture::Sable), CrossingValidity::IntraRegion);
        assert_eq!(Tincture::Vair.can_reference(Tincture::Ermine), CrossingValidity::IntraRegion);
    }
}
