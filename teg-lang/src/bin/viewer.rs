/// TEG-Lang interactive visual editor.
///
/// Renders the Phemic sheet and supports:
///   - Persistent layout (not rebuilt every frame)
///   - Node dragging (click+drag to move nodes within their region)
///   - Region/node selection with inspector details
///   - Toolbar: Reload, Run Fixpoint
///   - Right sidebar: Inspector, Permissions, Log tabs
///   - Bottom status bar: sheet mode, node/region counts, fixpoint status
use std::{fs, path::PathBuf, process};

use eframe::egui;
use egui::Rect;

use teg_lang::{
    dialogue::engine::{FixpointReport, PropagationEngine},
    render::{
        editor::{EditorState, FixpointSummary},
        layout::LayoutStore,
        sheet::{RenderConfig, render_sheet},
    },
};

fn main() -> eframe::Result<()> {
    // If a path argument is given, parse it; otherwise fall back to the built-in Fig. 2.
    let args: Vec<String> = std::env::args().collect();
    let (engine, source_path): (PropagationEngine, Option<PathBuf>) = if let Some(path) = args.get(1) {
        let src = fs::read_to_string(path).unwrap_or_else(|e| {
            eprintln!("viewer: cannot read '{}': {}", path, e);
            process::exit(1);
        });
        let eng = teg_lang::parser::parse(&src).unwrap_or_else(|e| {
            eprintln!("viewer: parse error: {}", e);
            process::exit(1);
        });
        (eng, Some(PathBuf::from(path)))
    } else {
        (build_fig2(), None)
    };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("TEG-Lang Editor")
            .with_inner_size([1100.0, 700.0]),
        ..Default::default()
    };
    eframe::run_native(
        "TEG-Lang Editor",
        options,
        Box::new(move |_cc| Ok(Box::new(TegViewer::new_from_engine(engine, source_path)))),
    )
}

// ── App state ─────────────────────────────────────────────────────────────────

struct TegViewer {
    engine: PropagationEngine,
    config: RenderConfig,
    editor_state: EditorState,
    source_path: Option<PathBuf>,
    reload_error: Option<String>,
}

impl TegViewer {
    fn new_from_engine(engine: PropagationEngine, source_path: Option<PathBuf>) -> Self {
        // Build the initial layout using a guessed canvas size.
        // The real canvas size will be applied on the first frame.
        let initial_canvas = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(760.0, 520.0));
        let layout = LayoutStore::auto_layout(&engine.sheet, initial_canvas);
        Self {
            editor_state: EditorState::new(layout),
            engine,
            config: RenderConfig::default(),
            source_path,
            reload_error: None,
        }
    }

    fn reload(&mut self, canvas: Rect) {
        if let Some(ref path) = self.source_path {
            match fs::read_to_string(path) {
                Ok(src) => match teg_lang::parser::parse(&src) {
                    Ok(new_engine) => {
                        let layout = LayoutStore::auto_layout(&new_engine.sheet, canvas);
                        self.editor_state = EditorState::new(layout);
                        self.engine = new_engine;
                        self.reload_error = None;
                    }
                    Err(e) => {
                        self.reload_error = Some(e.to_string());
                    }
                },
                Err(e) => {
                    self.reload_error = Some(e.to_string());
                }
            }
        }
    }
}

impl eframe::App for TegViewer {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // ── 1. Toolbar (top panel) ────────────────────────────────────────────
        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button("⟳ Reload").clicked() {
                    let canvas = ctx.available_rect();
                    self.reload(canvas);
                }
                if ui.button("▶ Fixpoint").clicked() {
                    let report: FixpointReport = self.engine.run_to_fixpoint();
                    self.editor_state.last_fixpoint = Some(FixpointSummary {
                        auto_eliminations: report.auto_eliminations,
                        mixed_mode_double_cuts: report.mixed_mode_double_cuts,
                        macro_firings: report.macro_firings,
                    });
                    ctx.request_repaint();
                }
                if let Some(ref err) = self.reload_error {
                    ui.colored_label(egui::Color32::RED, format!("Error: {}", err));
                }
            });
        });

        // ── 2. Status bar (must be added BEFORE central panel) ────────────────
        self.editor_state.show_status_bar(&self.engine, ctx);

        // ── 3. Sidebar (right panel) ──────────────────────────────────────────
        let pending_request = egui::SidePanel::right("sidebar")
            .min_width(280.0)
            .show(ctx, |ui| {
                self.editor_state.show_sidebar(&mut self.engine, ui)
            })
            .inner;

        if let Some(req) = pending_request {
            self.engine.interpreter_request(req);
            ctx.request_repaint();
        }

        // ── 4. Central panel — canvas ─────────────────────────────────────────
        egui::CentralPanel::default().show(ctx, |ui| {
            let canvas: Rect = ui.available_rect_before_wrap();

            // On first frame (or after a reload that guessed a canvas size),
            // re-run layout now that we know the real canvas rect.
            if self.editor_state
                .layout
                .region_bounds(self.engine.sheet.root.id)
                .is_none()
            {
                self.editor_state.layout =
                    LayoutStore::auto_layout(&self.engine.sheet, canvas);
            }

            // Handle mouse interaction before rendering.
            let _ = self.editor_state.handle_canvas_interaction(
                &self.engine,
                ctx,
                canvas,
                &self.config,
            );

            // Render the sheet.
            render_sheet(
                &self.engine.sheet,
                &self.editor_state.layout,
                ui.painter(),
                &self.config,
            );
        });
    }
}

// ── Roberts Fig. 2 construction ───────────────────────────────────────────────

fn build_fig2() -> PropagationEngine {
    use teg_lang::core::cut::CutMode;
    use teg_lang::core::sheet::{Node, PhemicSheet};
    use teg_lang::core::tincture::Tincture;

    let sheet = PhemicSheet::assertion();
    let root_id = sheet.root.id;
    let mut engine = PropagationEngine::new(sheet);

    let azure_id = engine
        .graphist_add_region(Tincture::Azure, CutMode::Verso, root_id)
        .expect("root region must exist");

    let recto_id = engine
        .graphist_add_region(Tincture::Argent, CutMode::Recto, azure_id)
        .expect("azure region must exist");

    engine
        .graphist_inscribe(Node::value("man"), azure_id)
        .unwrap();
    engine
        .graphist_inscribe(Node::value("falls_in_business"), azure_id)
        .unwrap();
    engine
        .graphist_inscribe(Node::value("tries"), recto_id)
        .unwrap();

    engine
}
