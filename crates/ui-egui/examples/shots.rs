//! The desktop's review shots: every persona in every reviewed state, rendered offscreen with
//! wgpu (no window) to `<out>/<persona>--<state>.png`, beside the terminal's `.txt` shots.
//!
//! `cargo run -p hallway-ui-egui --example shots -- [out/shots] [--dark] [--scale 1.5]`
//! then `hallway-cli gallery`.

use hallway_automation::shots::{host_for, shots_for};
use hallway_fixtures::{Scenario, personas};
use hallway_ui_egui::ChatApp;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dark = args.iter().any(|a| a == "--dark");
    let theme = args.iter().position(|a| a == "--theme").and_then(|i| args.get(i + 1)).cloned();
    let scale: f32 = args.iter().position(|a| a == "--scale").and_then(|i| args.get(i + 1)).and_then(|s| s.parse().ok()).unwrap_or(1.0);
    let out = args
        .iter()
        .enumerate()
        .find(|(i, a)| !a.starts_with("--") && a.parse::<f32>().is_err() && args.get(i.wrapping_sub(1)).is_none_or(|p| p != "--theme"))
        .map(|(_, a)| a.clone())
        .unwrap_or_else(|| "out/shots".into());
    if let Err(e) = run(std::path::Path::new(&out), dark, scale, theme.as_deref()) {
        eprintln!("shots: {e}");
        std::process::exit(1);
    }
}

/// Terminal cells to points: the desktop shows the same states at a desktop size.
fn points(size: (u16, u16)) -> egui::Vec2 {
    egui::vec2(f32::from(size.0) * 10.5, f32::from(size.1) * 25.0)
}

fn run(out: &std::path::Path, dark: bool, scale: f32, theme: Option<&str>) -> Result<(), String> {
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let mut n = 0;
    for name in personas::NAMES {
        let scenario = Scenario::load(name).map_err(|e| e.to_string())?;
        for shot in shots_for(&scenario) {
            let mut host = host_for(&scenario, &shot)?;
            if let Some(t) = theme {
                host.execute("appearance.set", &serde_json::json!({"theme": t}))?;
            }
            let mut app = ChatApp::new(host);
            app.dark = dark;
            // People's names come in every script: the installed fonts draw what the stack's own
            // faces lack (build with `--features system_fonts`); without them, boxes rather than
            // stopping.
            let mut harness = egui_kittest::Harness::builder()
                .with_size(points(shot.size))
                .with_pixels_per_point(scale)
                .allow_missing_glyphs()
                .wgpu()
                .build_ui_state(
                    |ui, app: &mut ChatApp| {
                        let ctx = ui.ctx().clone();
                        app.logic(&ctx);
                        app.ui(ui);
                    },
                    app,
                );
            hallway_ui_egui::fonts::install(&harness.ctx, hallway_ui_egui::fonts::Installed::Wait);
            harness.run_steps(4);
            let image = harness.render()?;
            let suffix = theme.map_or_else(|| if dark { "-dark".to_string() } else { String::new() }, |t| format!("-{t}"));
            let path = out.join(format!("{name}--{}{suffix}.png", shot.name));
            let file = std::fs::File::create(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            craft_png::write_8bit(std::io::BufWriter::new(file), image.width(), image.height(), craft_png::Layout::Rgba, image.as_raw())
                .map_err(|e| format!("{e:?}"))?;
            n += 1;
        }
    }
    eprintln!("wrote {n} desktop shots to {}", out.display());
    Ok(())
}
