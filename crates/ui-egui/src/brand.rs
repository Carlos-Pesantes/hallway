//! Hallway's original layered-portals app icon (`docs/assets/logo.svg`, authored for this project).
//!
//! Rendered directly from the same geometric primitives and gradients so desktop window/Dock icons
//! and the sidebar brand mark share one sharp source without extra image-decoding dependencies.

use egui::{ColorImage, IconData, Id, Image, Role, Sense, TextureHandle, TextureOptions, Ui, WidgetInfo, vec2};

const BRAND_TEXTURE_KEY: &str = "hallway-brand-icon-tex";

/// Hallway's 256×256 RGBA desktop application icon for [`egui::ViewportBuilder::with_icon`].
pub fn app_icon() -> IconData {
    let size = 256;
    IconData { rgba: render_rgba(size), width: size, height: size }
}

/// Draw Hallway's app icon at `size × size` points (cached once per `egui::Context` at 64×64 for
/// crisp Retina rendering).
pub(crate) fn paint_brand_icon(ui: &mut Ui, size: f32) {
    let key = Id::unique(BRAND_TEXTURE_KEY);
    let tex = if let Some(t) = ui.ctx().data(|d| d.get_temp::<TextureHandle>(key)) {
        t
    } else {
        let px = 64;
        let image = ColorImage::from_rgba_unmultiplied([px as usize, px as usize], &render_rgba(px));
        let handle = ui.ctx().load_texture("hallway-brand-icon", image, TextureOptions::LINEAR);
        ui.ctx().data_mut(|d| d.insert_temp(key, handle.clone()));
        handle
    };
    let r = ui.add(Image::new((tex.id(), vec2(size, size))).sense(Sense::hover()));
    r.widget_info(|| WidgetInfo::labeled(Role::Image, true, "Hallway icon"));
}

/// Render `docs/assets/logo.svg` into an `size × size` straight-RGBA pixel buffer.
pub(crate) fn render_rgba(size: u32) -> Vec<u8> {
    let n = size as usize;
    let mut out = vec![0u8; n * n * 4];
    let scale = 256.0 / (size as f32);
    // Slight supersample margin keeps arch strokes smooth at small sidebar sizes.
    let aa = scale.max(1.0);

    for iy in 0..n {
        let py = (iy as f32 + 0.5) * scale;
        for ix in 0..n {
            let px = (ix as f32 + 0.5) * scale;
            let mut acc = [0.0f32; 4];

            // 1. Rounded square tile: x=12..244, y=12..244, rx=54.
            let sd_tile = sd_round_rect(px - 128.0, py - 128.0, 116.0, 116.0, 54.0);
            let bg_t = (((px - 12.0) + (py - 12.0)) / 464.0).clamp(0.0, 1.0);
            let bg = lerp_rgb([25.0, 35.0, 40.0], [16.0, 21.0, 24.0], bg_t);
            over(&mut acc, bg, cov(sd_tile, aa));

            // Tile border: 3px stroke in #293840.
            let sd_border = sd_tile.abs() - 1.5;
            over(&mut acc, [41.0, 56.0, 64.0], cov(sd_border, aa));

            // 2. Outer portal arch: center (128, 120), r=72, width=16, bottom=198.
            let sd_outer = sd_arch_stroke(px, py, 120.0, 72.0, 8.0, 198.0);
            let t_outer = ((py - 48.0) / 150.0).clamp(0.0, 1.0);
            let c_outer = lerp_rgb([45.0, 123.0, 130.0], [20.0, 61.0, 66.0], t_outer);
            over(&mut acc, c_outer, cov(sd_outer, aa));

            // 3. Mid portal arch: center (128, 128), r=46, width=15, bottom=198.
            let sd_mid = sd_arch_stroke(px, py, 128.0, 46.0, 7.5, 198.0);
            let t_mid = ((py - 82.0) / 116.0).clamp(0.0, 1.0);
            let c_mid = lerp_rgb([109.0, 218.0, 218.0], [40.0, 148.0, 153.0], t_mid);
            over(&mut acc, c_mid, cov(sd_mid, aa));

            // 4. Inner sunlit doorway: center (128, 136), r=21, bottom=198.
            let sd_inner = sd_arch_fill(px, py, 136.0, 21.0, 198.0);
            let t_inner = ((py - 115.0) / 83.0).clamp(0.0, 1.0);
            let c_inner = lerp_rgb([252.0, 224.0, 155.0], [229.0, 169.0, 66.0], t_inner);
            over(&mut acc, c_inner, cov(sd_inner, aa));

            // 5. Base threshold line: (46, 199) to (210, 199), width=4, round caps.
            let sd_floor = (px - px.clamp(46.0, 210.0)).hypot(py - 199.0) - 2.0;
            over(&mut acc, [49.0, 73.0, 80.0], cov(sd_floor, aa));

            let idx = (iy * n + ix) * 4;
            if acc[3] > 1e-4 {
                out[idx] = (acc[0] / acc[3]).round().clamp(0.0, 255.0) as u8;
                out[idx + 1] = (acc[1] / acc[3]).round().clamp(0.0, 255.0) as u8;
                out[idx + 2] = (acc[2] / acc[3]).round().clamp(0.0, 255.0) as u8;
                out[idx + 3] = (acc[3] * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

fn sd_round_rect(dx: f32, dy: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = dx.abs() - (hx - r);
    let qy = dy.abs() - (hy - r);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

fn sd_arch_fill(px: f32, py: f32, cy: f32, r: f32, bottom: f32) -> f32 {
    let d_disk = (px - 128.0).hypot(py - cy) - r;
    let rx = (px - 128.0).abs() - r;
    let mid_y = 0.5 * (cy + bottom);
    let half_h = 0.5 * (bottom - cy);
    let ry = (py - mid_y).abs() - half_h;
    let d_rect = rx.max(0.0).hypot(ry.max(0.0)) + rx.max(ry).min(0.0);
    d_disk.min(d_rect)
}

fn sd_arch_stroke(px: f32, py: f32, cy: f32, r: f32, hw: f32, bottom: f32) -> f32 {
    let d_outer = sd_arch_fill(px, py, cy, r + hw, bottom);
    // Extend inner cut past `bottom` so the arch legs end with flat butt caps at `py == bottom`.
    let d_inner = sd_arch_fill(px, py, cy, (r - hw).max(0.0), bottom + hw + 10.0);
    d_outer.max(-d_inner)
}

fn cov(sd: f32, aa: f32) -> f32 {
    (0.5 - sd / aa).clamp(0.0, 1.0)
}

fn lerp_rgb(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

/// Premultiplied source-over compositing.
fn over(dst: &mut [f32; 4], rgb: [f32; 3], alpha: f32) {
    if alpha <= 0.0 {
        return;
    }
    let inv = 1.0 - alpha;
    dst[0] = rgb[0] * alpha + dst[0] * inv;
    dst[1] = rgb[1] * alpha + dst[1] * inv;
    dst[2] = rgb[2] * alpha + dst[2] * inv;
    dst[3] = alpha + dst[3] * inv;
}

#[cfg(test)]
mod tests {
    use super::app_icon;

    #[test]
    fn app_icon_has_expected_dimensions_transparent_corners_and_warm_portal_center() {
        let icon = app_icon();
        assert_eq!(icon.width, 256);
        assert_eq!(icon.height, 256);
        assert_eq!(icon.rgba.len(), 256 * 256 * 4);
        // Outer corner is transparent (rounded tile inset).
        assert_eq!(icon.rgba[3], 0, "top-left corner is transparent");
        // Sunlit amber doorway near (128, 160) is warm and opaque.
        let center = (160 * 256 + 128) * 4;
        assert_eq!(icon.rgba[center + 3], 255);
        assert!(icon.rgba[center] > icon.rgba[center + 2], "inner portal is warm amber (R > B)");
    }
}
