//! Synthetic pictures for the fixture provider: drawn in code from the picture's id, so they are
//! our own work and every run gets the same ones (provenance: this file).

use hallway_model::ImageId;
use hallway_provider::ProviderEvent;

/// Size when the message gave none.
const DEFAULT_SIZE: (u32, u32) = (640, 360);
/// Fixture pictures are never larger than this.
const MAX_SIDE: u32 = 1200;

/// The answer to `loadImage` for `id`. Ids containing `missing` fail as a service would;
/// ids containing `broken` arrive as bytes no decoder reads.
pub fn answer(id: &ImageId, size: Option<(u32, u32)>) -> ProviderEvent {
    if id.as_str().contains("missing") {
        return ProviderEvent::ImageFailed { id: id.clone(), error: "the picture was removed".into() };
    }
    if id.as_str().contains("broken") {
        return ProviderEvent::Image { id: id.clone(), media_type: Some("image/png".into()), bytes: b"not a picture".to_vec() };
    }
    let (w, h) = size.unwrap_or(DEFAULT_SIZE);
    let (w, h) = (w.clamp(1, MAX_SIDE), h.clamp(1, MAX_SIDE));
    let mut bytes = Vec::new();
    match craft_png::write_8bit(&mut bytes, w, h, craft_png::Layout::Rgb, &draw(id.as_str(), w, h)) {
        Ok(()) => ProviderEvent::Image { id: id.clone(), media_type: Some("image/png".into()), bytes },
        Err(e) => ProviderEvent::ImageFailed { id: id.clone(), error: e.to_string() },
    }
}

/// A diagonal two-colour wash with a few bars, coloured by a hash of `seed`.
fn draw(seed: &str, w: u32, h: u32) -> Vec<u8> {
    let hash = seed.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    let [a0, a1, a2, b0, b1, b2, bars, _] = hash.to_le_bytes();
    let from = [a0 / 2 + 64, a1 / 2 + 64, a2 / 2 + 64];
    let to = [b0 / 3, b1 / 3, b2 / 3];
    let bars = u32::from(bars % 4) + 3;
    let mut out = Vec::with_capacity((w as usize) * (h as usize) * 3);
    for y in 0..h {
        for x in 0..w {
            let t = (u64::from(x) * u64::from(h) + u64::from(y) * u64::from(w)) * 255 / (2 * u64::from(w) * u64::from(h)).max(1);
            let t = u16::try_from(t.min(255)).unwrap_or(255);
            let bar = h / 6 > 0 && y > h / 4 && (x * bars / w.max(1)).is_multiple_of(2) && y < h - (x * bars / w.max(1) + 1) * h / (bars + 2);
            for c in 0..3 {
                let mix = (u16::from(from[c]) * (255 - t) + u16::from(to[c]) * t) / 255;
                let mix = u8::try_from(mix).unwrap_or(u8::MAX);
                out.push(if bar { mix / 3 + 160 } else { mix });
            }
        }
    }
    out
}
