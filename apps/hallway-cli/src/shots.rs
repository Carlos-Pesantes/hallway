//! Review shots: every persona in its main states, as the screen text and the view JSON. The
//! desktop front-end writes PNGs of the same states (`hallway-ui-egui`'s `shots` example).

use std::path::Path;

use hallway_automation::shots::{host_for, shots_for};
use hallway_fixtures::{Scenario, personas};

/// Write every shot of every persona to `out`: `<persona>--<state>.txt` and `.json`.
pub(crate) fn write_all(out: &Path) -> Result<usize, String> {
    std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let mut n = 0;
    for name in personas::NAMES {
        let scenario = Scenario::load(name).map_err(|e| e.to_string())?;
        for shot in shots_for(&scenario) {
            let host = host_for(&scenario, &shot)?;
            let base = out.join(format!("{name}--{}", shot.name));
            let text = hallway_tui::render_text(&host.session.view(), shot.size.0, shot.size.1);
            std::fs::write(base.with_extension("txt"), text).map_err(|e| e.to_string())?;
            let inspect = serde_json::to_string_pretty(&host.session.inspect()).map_err(|e| e.to_string())?;
            std::fs::write(base.with_extension("json"), inspect).map_err(|e| e.to_string())?;
            n += 1;
        }
    }
    Ok(n)
}
