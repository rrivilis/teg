/// The cut is a single topological operation with two modes.
///
/// Both modes divide a surface into interior and exterior. The semantic
/// difference is what happens to the excised interior piece:
///
/// - `Verso`: the piece is overturned, exposing the reverse (verso) face.
///   The verso represents the modal/possible. The result is modal negation:
///   "it is not possible (in the surrounding tincture's sense) that G".
///   Rendered as a solid closed oval.
///
/// - `Recto`: the piece is left in place, undisturbed.
///   The result is factual negation within the current mode of truth:
///   "it is not the case that G".
///   Rendered as a finely dotted closed oval.
///
/// These are NOT two different logical connectives. They are two behaviors
/// of the same gesture. The implementation reflects this: one type, one field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CutMode {
    Verso,
    Recto,
}

impl CutMode {
    /// Two cuts of the same mode cancel under double-cut elimination (Permission 4).
    ///
    ///   verso_cut { verso_cut { G } }  ≡  G
    ///   recto_cut { recto_cut { G } }  ≡  G
    ///
    /// A mixed pair does NOT cancel. Instead:
    ///
    ///   verso_cut { recto_cut { G } }  ≡  ◇_t(¬G)   (it is possible that not-G)
    ///   recto_cut { verso_cut { G } }  ≡  □_t(¬G)   (it is necessarily not-G)
    ///
    /// The permission engine uses this to gate double-cut elimination.
    pub fn cancels_with(self, inner: CutMode) -> bool {
        self == inner
    }

    /// The parity contribution of this cut: every cut boundary adds one level
    /// of nesting. Used by the propagation engine when computing enclosure parity.
    pub fn parity_increment(self) -> usize {
        1 // both modes increment depth equally; mode affects semantics, not parity
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_mode_cancels() {
        assert!(CutMode::Verso.cancels_with(CutMode::Verso));
        assert!(CutMode::Recto.cancels_with(CutMode::Recto));
    }

    #[test]
    fn mixed_mode_does_not_cancel() {
        assert!(!CutMode::Verso.cancels_with(CutMode::Recto));
        assert!(!CutMode::Recto.cancels_with(CutMode::Verso));
    }

    #[test]
    fn both_modes_increment_parity_equally() {
        assert_eq!(CutMode::Verso.parity_increment(), CutMode::Recto.parity_increment());
    }
}
