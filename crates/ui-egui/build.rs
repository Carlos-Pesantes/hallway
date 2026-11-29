//! Embeds the craft-fonts faces from the checkout `CRAFT_FONTS_DIR` names (craft-fonts-build);
//! without one the table is empty and the desktop draws with egui's faces and the installed fonts.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    if let Err(e) = craft_fonts_build::Embed::new().write("craft_fonts.rs") {
        println!("cargo::error={e}");
    }
}
