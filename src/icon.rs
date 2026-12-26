// Shared with build.rs through include!, so this file only uses the standard library.

/// A "G" drawn as an LED matrix.
const GLYPH: [&str; 7] = [".#####.", "#.....#", "#......", "#..####", "#.....#", "#.....#", ".#####."];

/// The app icon as RGBA pixels.
pub fn rgba(size: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    let s = size as f32;
    let cell = s * 0.72 / 7.0;
    let start = (s - cell * 7.0) / 2.0;
    for y in 0..size {
        for x in 0..size {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            // Rounded square background.
            let r = s * 0.2;
            let dx = (r - px).max(px - (s - r)).max(0.0);
            let dy = (r - py).max(py - (s - r)).max(0.0);
            let cover = (r - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
            let mut color = [20.0f32, 20.0, 20.0];
            let (cx, cy) = ((px - start) / cell, (py - start) / cell);
            if (0.0..7.0).contains(&cx) && (0.0..7.0).contains(&cy) {
                let lit = GLYPH[cy as usize].as_bytes()[cx as usize] == b'#';
                let (fx, fy) = ((cx.fract() - 0.5) * cell, (cy.fract() - 0.5) * cell);
                let dot = (cell * 0.42 - (fx * fx + fy * fy).sqrt() + 0.5).clamp(0.0, 1.0);
                let target = if lit { [255.0, 25.0, 41.0] } else { [44.0, 40.0, 41.0] };
                for i in 0..3 {
                    color[i] += (target[i] - color[i]) * dot;
                }
            }
            out.extend([color[0] as u8, color[1] as u8, color[2] as u8, (cover * 255.0) as u8]);
        }
    }
    out
}
