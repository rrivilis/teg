/// Inference rules are named, tincture-sensitive rewrites that the fixpoint
/// engine can apply automatically.
///
/// A rule separates its license check (scan) from its transformation (apply),
/// matching the permissions pattern, but adds a name and operates at a
/// higher level than individual permissions.
use crate::core::sheet::{PhemicSheet, RegionId};
use crate::dialogue::log::DialogueLog;

pub trait InferenceRule {
    fn name(&self) -> &'static str;
    /// Find all region IDs where this rule can fire.
    fn scan(&self, sheet: &PhemicSheet) -> Vec<RegionId>;
    /// Apply the rule to a specific region. Returns true if the sheet was modified.
    fn apply(&self, sheet: &mut PhemicSheet, log: &mut DialogueLog, region: RegionId) -> bool;
}
