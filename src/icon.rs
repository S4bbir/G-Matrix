// Shared with build.rs through include!, so this file only uses the standard library.

/// The plate with two cut corners, as parts of the icon's size.
const PLATE: [[f32; 2]; 6] = [[0.03, 0.03], [0.77, 0.03], [0.97, 0.23], [0.97, 0.97], [0.23, 0.97], [0.03, 0.77]];

/// The outline of the "G", clockwise.
const GLYPH: [[f32; 2]; 16] = [
    [0.36, 0.22], [0.80, 0.22], [0.71, 0.355], [0.415, 0.355], [0.345, 0.425], [0.345, 0.61], [0.39, 0.655], [0.655, 0.655],
    [0.655, 0.59], [0.45, 0.59], [0.53, 0.47], [0.80, 0.47], [0.80, 0.79], [0.33, 0.79], [0.20, 0.66], [0.20, 0.38],
];
/// Whether a point is inside a shape, how far its nearest edge is, and how much that edge faces the light at the upper left.
fn look(shape: &[[f32; 2]], x: f32, y: f32) -> (bool, f32, f32) {
    let (mut inside, mut nearest, mut light) = (false, f32::MAX, 0.0);
    for (i, &[ax, ay]) in shape.iter().enumerate() {
        let [bx, by] = shape[(i + 1) % shape.len()];
        let (vx, vy) = (bx - ax, by - ay);
        let length = vx.hypot(vy);
        if length == 0.0 {
            continue;
        }
        if (ay > y) != (by > y) && x < ax + (y - ay) / vy * vx {
            inside = !inside;
        }
        let along = (((x - ax) * vx + (y - ay) * vy) / (length * length)).clamp(0.0, 1.0);
        let far = (x - ax - along * vx).hypot(y - ay - along * vy);
        if far < nearest {
            (nearest, light) = (far, (vx - vy) / length * std::f32::consts::FRAC_1_SQRT_2);
        }
    }
    (inside, nearest, light)
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t.clamp(0.0, 1.0))
}

/// The app icon as RGBA pixels: a steel "G" with lit edges and a red side, on a dark plate.
pub fn rgba(size: u32) -> Vec<u8> {
    /// Points looked at along each side of a pixel, for smooth edges.
    const FINE: u32 = 4;
    // A larger letter stays clear in the taskbar and the tray.
    let scale = if size <= 24 { 1.18 } else { 1.06 };
    let outline = GLYPH.map(|p| p.map(|v| 0.5 + (v - 0.5) * scale));
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let (mut sum, mut count) = ([0.0f32; 3], 0.0f32);
            for n in 0..FINE * FINE {
                let at = |pixel: u32, part: u32| (pixel as f32 + (part as f32 + 0.5) / FINE as f32) / size as f32;
                let (px, py) = (at(x, n % FINE), at(y, n / FINE));
                if !look(&PLATE, px, py).0 {
                    continue;
                }
                let (letter, edge, light) = look(&outline, px, py);
                let color = if letter {
                    let steel = mix([217.0, 220.0, 226.0], [143.0, 148.0, 159.0], (py - 0.2) / 0.6);
                    match light {
                        _ if edge > 0.012 => steel,
                        l if l > 0.0 => mix(steel, [255.0; 3], 0.3 + 0.55 * l),
                        l => mix(steel, [40.0, 42.0, 48.0], 0.3 - 0.55 * l),
                    }
                } else if look(&outline, px - 0.018, py - 0.022).0 {
                    [227.0, 20.0, 47.0]
                } else {
                    mix([43.0, 45.0, 51.0], [11.0, 11.0, 13.0], py)
                };
                count += 1.0;
                for i in 0..3 {
                    sum[i] += color[i];
                }
            }
            let color = sum.map(|v| (v / count.max(1.0)).round() as u8);
            out.extend([color[0], color[1], color[2], (count * 255.0 / (FINE * FINE) as f32).round() as u8]);
        }
    }
    out
}
