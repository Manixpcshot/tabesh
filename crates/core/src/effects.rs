//! Light effects drawn by Tabesh itself, frame by frame: what each light of a
//! device shows at a moment. A device that only takes one colour at a time gets
//! the first light of a short strip, so every effect still moves on it.

use crate::rgb::Color;

/// Shorter devices are drawn as the start of a strip this long.
const SHORTEST: usize = 16;

/// The colour at `at` along the palette, which wraps around.
fn gradient(palette: &[Color], at: f32) -> Color {
    let count = palette.len();
    if count == 0 {
        return [255; 3];
    }
    let at = at.rem_euclid(1.0) * count as f32;
    let (from, share) = (at as usize % count, at.fract());
    let (a, b) = (palette[from], palette[(from + 1) % count]);
    std::array::from_fn(|i| {
        (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * share).round() as u8
    })
}

fn hue(at: f32) -> Color {
    const WHEEL: [Color; 6] = [
        [255, 0, 0],
        [255, 255, 0],
        [0, 255, 0],
        [0, 255, 255],
        [0, 0, 255],
        [255, 0, 255],
    ];
    gradient(&WHEEL, at)
}

fn dim(color: Color, level: f32) -> Color {
    color.map(|c| (f32::from(c) * level.clamp(0.0, 1.0)).round() as u8)
}

/// A repeatable random number in `0..1`.
fn noise(a: usize, b: u32) -> f32 {
    let mut x = (a as u32)
        .wrapping_mul(0x9E37_79B9)
        .wrapping_add(b.wrapping_mul(0x85EB_CA6B));
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    (x % 1000) as f32 / 1000.0
}

/// The colours of `count` lights, `seconds` after the effect began, at
/// `brightness` percent. `None` for a style Tabesh does not know.
pub fn frame(
    style: &str,
    palette: &[Color],
    count: usize,
    seconds: f32,
    brightness: u8,
) -> Option<Vec<Color>> {
    let t = seconds;
    let length = count.max(SHORTEST);
    let first = palette.first().copied().unwrap_or([255; 3]);
    let light = |i: usize| -> Option<Color> {
        let x = i as f32 / length as f32;
        let wave = |phase: f32| (phase * std::f32::consts::TAU).sin() * 0.5 + 0.5;
        Some(match style {
            "breathe" => {
                let breath = t / 4.0;
                let color = palette
                    .get(breath as usize % palette.len().max(1))
                    .copied()
                    .unwrap_or(first);
                dim(color, 0.05 + 0.95 * wave(breath - 0.25))
            }
            "rainbow" => hue(x + t * 0.15),
            "cycle" => hue(t * 0.08),
            "fill" => {
                // Fills from one end, then empties again.
                let level = 1.0 - ((t / 3.0).rem_euclid(2.0) - 1.0).abs();
                dim(first, (level * length as f32 - i as f32 + 0.15).clamp(0.05, 1.0))
            }
            "wave" => dim(
                gradient(palette, t * 0.05),
                0.12 + 0.88 * wave(t * 0.6 - x * 2.0),
            ),
            "comet" => {
                let head = (t * 0.6).rem_euclid(1.0);
                let behind = (head - x).rem_euclid(1.0);
                dim(gradient(palette, t * 0.07), (1.0 - behind * 2.5).max(0.04))
            }
            "twinkle" => {
                let phase = t * 0.9 + noise(i, 1);
                let lit = noise(i, phase as u32) > 0.55;
                let level = if lit { (phase.fract() * std::f32::consts::PI).sin() } else { 0.0 };
                dim(first, 0.18 + 0.82 * level)
            }
            "pulse" => {
                // Two beats, then a rest.
                let beat = t.rem_euclid(1.6);
                let thump = |at: f32| (1.0 - (beat - at).abs() / 0.16).max(0.0);
                dim(first, 0.06 + 0.94 * thump(0.16).max(thump(0.52)))
            }
            "flow" => gradient(palette, x * 0.8 + t * 0.07),
            "sparkle" => {
                let base = gradient(palette, x * 0.8 + t * 0.05);
                let phase = t * 2.5 + noise(i, 2);
                if noise(i, phase as u32) > 0.9 {
                    let glint = (phase.fract() * std::f32::consts::PI).sin();
                    std::array::from_fn(|c| {
                        (f32::from(base[c]) + (255.0 - f32::from(base[c])) * glint) as u8
                    })
                } else {
                    dim(base, 0.75)
                }
            }
            _ => return None,
        })
    };
    let level = f32::from(brightness.min(100)) / 100.0;
    (0..count)
        .map(|i| light(i).map(|color| dim(color, level)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const STYLES: [&str; 10] = [
        "breathe", "rainbow", "cycle", "fill", "wave", "comet", "twinkle", "pulse", "flow",
        "sparkle",
    ];

    #[test]
    fn every_style_moves_even_on_one_light() {
        let palette = [[255, 0, 0], [0, 0, 255]];
        for style in STYLES {
            assert_eq!(frame(style, &palette, 30, 1.0, 100).unwrap().len(), 30);
            let first = frame(style, &palette, 1, 0.0, 100).unwrap();
            let moved = (1..200).any(|step| {
                frame(style, &palette, 1, step as f32 * 0.1, 100).unwrap() != first
            });
            assert!(moved, "{style} stands still");
        }
    }

    #[test]
    fn brightness_and_unknown_styles() {
        assert_eq!(frame("flow", &[[200, 100, 0]], 2, 0.0, 50).unwrap()[0], [100, 50, 0]);
        assert_eq!(frame("flow", &[], 1, 0.0, 100).unwrap(), [[255; 3]]);
        assert!(frame("disco", &[], 1, 0.0, 100).is_none());
    }
}
