/// Render module: immediate-mode visual output for the Phemic sheet.
///
/// Sub-modules:
///   layout    — LayoutStore: maps NodeIds/RegionIds to screen coordinates
///   tinctures — heraldic fill patterns
///   cuts      — solid/dotted oval cut boundaries
///   edges     — node shapes and edge lines
///   sheet     — top-level render_sheet entry point
pub mod layout;
pub mod tinctures;
pub mod cuts;
pub mod edges;
pub mod sheet;
pub mod editor;
