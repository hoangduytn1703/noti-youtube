//! The app icon, drawn in code: a red rounded square with a white "play" triangle.
//! Shared by build.rs (exe icon) and the app (tray icon).

/// RGBA pixels (top-down rows) of the icon at `size` x `size`.
pub fn rgba(size: u32) -> Vec<u8> {
    const SAMPLES: u32 = 4; // 4x4 supersampling for smooth edges
    let s = size as f32;
    let radius = s * 0.22;
    let (ax, ay) = (s * 0.38, s * 0.27);
    let (bx, by) = (s * 0.38, s * 0.73);
    let (cx, cy) = (s * 0.76, s * 0.50);
    let in_rounded_rect = |x: f32, y: f32| {
        let dx = (radius - x).max(x - (s - radius)).max(0.0);
        let dy = (radius - y).max(y - (s - radius)).max(0.0);
        dx * dx + dy * dy <= radius * radius
    };
    let edge = |px: f32, py: f32, qx: f32, qy: f32, x: f32, y: f32| (qx - px) * (y - py) - (qy - py) * (x - px);
    let in_triangle = |x: f32, y: f32| {
        let (e1, e2, e3) = (edge(ax, ay, bx, by, x, y), edge(bx, by, cx, cy, x, y), edge(cx, cy, ax, ay, x, y));
        (e1 >= 0.0 && e2 >= 0.0 && e3 >= 0.0) || (e1 <= 0.0 && e2 <= 0.0 && e3 <= 0.0)
    };
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for py in 0..size {
        for px in 0..size {
            let (mut shape, mut white) = (0u32, 0u32);
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let x = px as f32 + (sx as f32 + 0.5) / SAMPLES as f32;
                    let y = py as f32 + (sy as f32 + 0.5) / SAMPLES as f32;
                    if in_rounded_rect(x, y) {
                        shape += 1;
                        if in_triangle(x, y) {
                            white += 1;
                        }
                    }
                }
            }
            let total = (SAMPLES * SAMPLES) as f32;
            let alpha = shape as f32 / total;
            let w = if shape > 0 { white as f32 / shape as f32 } else { 0.0 };
            let mix = |red: f32| (red * (1.0 - w) + 255.0 * w).round() as u8;
            out.extend_from_slice(&[mix(255.0), mix(0.0), mix(51.0), (alpha * 255.0).round() as u8]);
        }
    }
    out
}

/// An .ico file (32-bit BMP entries) holding the icon at the given sizes (each <= 256).
#[allow(dead_code)] // used by build.rs only
pub fn ico(sizes: &[u32]) -> Vec<u8> {
    let images: Vec<Vec<u8>> = sizes
        .iter()
        .map(|&size| {
            let pixels = rgba(size);
            let mask_row = (size.div_ceil(32) * 4) as usize;
            let mut img = Vec::new();
            // BITMAPINFOHEADER; height is doubled (XOR image + AND mask).
            img.extend_from_slice(&40u32.to_le_bytes());
            img.extend_from_slice(&(size as i32).to_le_bytes());
            img.extend_from_slice(&((size * 2) as i32).to_le_bytes());
            img.extend_from_slice(&1u16.to_le_bytes());
            img.extend_from_slice(&32u16.to_le_bytes());
            img.extend_from_slice(&[0u8; 24]);
            for row in (0..size as usize).rev() {
                for col in 0..size as usize {
                    let i = (row * size as usize + col) * 4;
                    img.extend_from_slice(&[pixels[i + 2], pixels[i + 1], pixels[i], pixels[i + 3]]);
                }
            }
            img.extend(std::iter::repeat_n(0u8, mask_row * size as usize));
            img
        })
        .collect();
    let mut out = Vec::new();
    out.extend_from_slice(&[0, 0, 1, 0]);
    out.extend_from_slice(&(sizes.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * sizes.len() as u32;
    for (&size, img) in sizes.iter().zip(&images) {
        let dim = if size >= 256 { 0 } else { size as u8 };
        out.extend_from_slice(&[dim, dim, 0, 0]);
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&(img.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += img.len() as u32;
    }
    for img in images {
        out.extend_from_slice(&img);
    }
    out
}
