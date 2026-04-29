//! teg-run: CLI binary for TEG-Lang.
//!
//! Reads a `.teg` source file, parses it into a PropagationEngine,
//! runs to fixpoint, then opens an eframe window showing the rendered sheet.
//!
//! Usage: teg-run <file.teg>

use std::{fs, process};

use eframe::egui;
use teg_lang::core::sheet::SheetMode;
use teg_lang::dialogue::engine::PropagationEngine;
use teg_lang::render::layout::LayoutStore;
use teg_lang::render::sheet::{RenderConfig, render_sheet};

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let path = args.get(1).unwrap_or_else(|| {
        eprintln!("usage: teg-run <file.teg>");
        process::exit(1);
    });
    let source = fs::read_to_string(path).unwrap_or_else(|e| {
        eprintln!("teg-run: cannot read '{}': {}", path, e);
        process::exit(1);
    });
    let mut engine = teg_lang::parser::parse(&source).unwrap_or_else(|e| {
        eprintln!("teg-run: {}", e);
        process::exit(1);
    });
    let report = engine.run_to_fixpoint();
    if report.auto_eliminations > 0 {
        eprintln!("teg-run: {} double-cut(s) auto-eliminated", report.auto_eliminations);
    }
    let mode_label = match engine.sheet.mode {
        SheetMode::Assertion     => "Sheet of Assertion",
        SheetMode::Interrogation => "Sheet of Interrogation",
        SheetMode::Destination   => "Sheet of Destination",
    };
    let title = format!("TEG-Lang — {} ({})", path, mode_label);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(title)
            .with_inner_size([900.0, 640.0]),
        ..Default::default()
    };
    eframe::run_native(
        "TEG-Lang",
        options,
        Box::new(move |_cc| Ok(Box::new(TegRunApp {
            engine,
            config: RenderConfig::default(),
        }))),
    )
}

struct TegRunApp {
    engine: PropagationEngine,
    config: RenderConfig,
}

impl eframe::App for TegRunApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ctx, |ui| {
            let canvas = ui.available_rect_before_wrap();
            let layout = LayoutStore::auto_layout(&self.engine.sheet, canvas);
            render_sheet(&self.engine.sheet, &layout, ui.painter(), &self.config);
        });
    }
}
