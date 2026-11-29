//! The desktop's fonts: craft-ui's UI font stack, the same fallback order as every Craft app
//! (egui's faces, craft-fonts faces when the build embeds them, then the installed system fonts,
//! then emoji), so names and messages in any script draw instead of showing boxes.
//!
//! A `bold` family draws strong text. It is only really bold when its first face is a bold one:
//! the installed fonts only fill in characters the stack lacks, and egui's own faces have no bold,
//! so today it is regular text and [`has_bold`] says so. Markup then keeps an underline as its
//! cue. A Latin bold face in the stack (craft-fonts' Latin faces aren't in its build pipeline
//! yet) turns real bold on with no other change.

use craft_fonts_build::EmbeddedFace;
use craft_ui::fonts::{CraftFace, Family, I18nScripts, SystemFonts, UiFonts};
use egui::FontFamily;

/// craft-fonts faces; empty unless built with `CRAFT_FONTS_DIR`.
static CRAFT_FONTS: &[EmbeddedFace] = include!(concat!(env!("OUT_DIR"), "/craft_fonts.rs"));

/// Noto Color Emoji (COLRv1, googlefonts/noto-emoji v2.051, SIL Open Font License 1.1, its
/// licence beside it): every emoji in colour, the same on every machine and on the web.
static COLOR_EMOJI: &[u8] = include_bytes!("../fonts/Noto-COLRv1.ttf");

/// What the colour emoji face is called in the stack.
const COLOR_EMOJI_FACE: &str = "Noto Color Emoji";

/// The family strong text draws in.
pub const BOLD: &str = "bold";

/// Where [`has_bold`] is kept in the context.
const HAS_BOLD: &str = "hallway:has-bold";

/// Whether the stack asks the installed fonts (the `system_fonts` feature; nothing without it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Installed {
    /// Only the stack's own faces: every machine draws the same (tests).
    Off,
    /// Indexed on a background thread; text draws with the stack's faces until then (the app).
    Background,
    /// Indexed before the first lookup returns (offscreen shots, which draw one frame).
    Wait,
}

/// Install the font stack.
pub fn install(ctx: &egui::Context, installed: Installed) {
    let faces: Vec<CraftFace> = CRAFT_FONTS.iter().copied().map(CraftFace::from).collect();
    let system = installed != Installed::Off && cfg!(feature = "system_fonts");
    let order = if system { SystemFonts::AfterCraft } else { SystemFonts::Off };
    let mut fonts = UiFonts::new(&I18nScripts).family(Family::named(BOLD).weight(700)).craft_faces(&faces).system_fonts(order);
    if installed == Installed::Wait
        && let Some(provider) = craft_ui::fonts::system_font_provider("en")
    {
        fonts = fonts.system_provider(provider);
    }
    let mut stack = fonts.stack();
    // Colour emoji ahead of egui's black-and-white ones (and of installed fonts with a few emoji
    // of their own), so every emoji looks the same everywhere.
    let families: Vec<FontFamily> = stack.definitions.families.keys().cloned().collect();
    for family in families {
        let chain = stack.chain(&family);
        let at = chain.iter().position(|n| n == "NotoEmoji-Regular").unwrap_or(chain.len().min(1));
        stack.insert(&family, at, COLOR_EMOJI_FACE, egui::FontData::from_static(COLOR_EMOJI));
    }
    stack.install(ctx);
    let bold = stack.chain(&FontFamily::Name(BOLD.into())).first().is_some_and(|face| is_bold(face));
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(HAS_BOLD), bold));
}

/// A face name that says it is bold: a craft face's style (`… Bold`, `… SemiBold`) or a variable
/// face set to a bold weight (`… @700`).
fn is_bold(name: &str) -> bool {
    name.ends_with("Bold") || name.rsplit_once(" @").and_then(|(_, w)| w.parse::<u16>().ok()).is_some_and(|w| w >= 600)
}

/// Whether the `bold` family draws bold, not regular text standing in.
pub fn has_bold(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp(egui::Id::unique(HAS_BOLD))).unwrap_or(false)
}

/// The family for strong text where the stack has it.
pub fn bold_family(ctx: &egui::Context) -> FontFamily {
    if ctx.fonts(|f| f.families().contains(&FontFamily::Name(BOLD.into()))) { FontFamily::Name(BOLD.into()) } else { FontFamily::Proportional }
}
