//! Works out the lighting effects the keyboard cannot do alone, on its own thread.
use crate::{aura::{self, Effect, Lighting, Speed}, display, gpu::GpuMode, lamps::{Canvas, Colors, mix}, spectrum::Listener};
use std::{sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}}, thread::{self, JoinHandle}, time::{Duration, Instant}};

/// What the effects depend on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scene {
    pub light: Lighting,
    pub cpu_temp: u16,
    pub battery: u8,
    pub gpu: Option<GpuMode>,
}

struct Shared {
    scene: Mutex<Scene>,
    running: AtomicBool,
    error: Mutex<Option<String>>,
}

/// What the keyboard is being shown right now, for the preview in the window.
static NOW: Mutex<Option<Colors>> = Mutex::new(None);
pub fn now() -> Option<Colors> {
    *NOW.lock().unwrap_or_else(|e| e.into_inner())
}
fn set_now(colors: Option<Colors>) {
    *NOW.lock().unwrap_or_else(|e| e.into_inner()) = colors;
}

pub struct Painter {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Painter {
    pub fn start(scene: Scene) -> Self {
        let shared = Arc::new(Shared { scene: Mutex::new(scene), running: AtomicBool::new(true), error: Mutex::default() });
        let copy = shared.clone();
        Self { shared, thread: Some(thread::spawn(move || paint(&copy))) }
    }
    pub fn update(&self, scene: Scene) {
        *self.shared.scene.lock().unwrap_or_else(|e| e.into_inner()) = scene;
    }
    pub fn take_error(&self) -> Option<String> {
        self.shared.error.lock().unwrap_or_else(|e| e.into_inner()).take()
    }
}
impl Drop for Painter {
    fn drop(&mut self) {
        self.shared.running.store(false, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        set_now(None);
    }
}

/// Hue from 0 to 1.
fn hue(color: [u8; 3]) -> f32 {
    let [r, g, b] = color.map(|c| c as f32);
    let (high, low) = (r.max(g).max(b), r.min(g).min(b));
    if high == low {
        return 0.0;
    }
    let d = high - low;
    let h = if high == r { (g - b) / d } else if high == g { 2.0 + (b - r) / d } else { 4.0 + (r - g) / d };
    (h / 6.0).rem_euclid(1.0)
}
fn bright(hue: f32, value: f32) -> [u8; 3] {
    [5.0, 3.0, 1.0].map(|n| {
        let k = (n + hue * 6.0) % 6.0;
        (value * 255.0 * (1.0 - k.min(4.0 - k).clamp(0.0, 1.0))) as u8
    })
}

pub fn music(base: [u8; 3], levels: [f32; 4]) -> Colors {
    std::array::from_fn(|i| bright((hue(base) + i as f32 / 4.5) % 1.0, levels[i]))
}
fn pulse(base: [u8; 3], levels: [f32; 4]) -> Colors {
    // The beat is mostly in the bass.
    let loud = (levels[0] * 0.7 + levels[1] * 0.3).max(levels[2] * 0.4);
    [mix([0; 3], base, loud.clamp(0.0, 1.0)); 4]
}

#[derive(Default)]
struct Stars {
    glow: [f32; 4],
    seed: u32,
}
impl Stars {
    fn next(&mut self, light: &Lighting) -> Colors {
        let pace = match light.speed {
            Speed::Slow => 0.6,
            Speed::Medium => 1.0,
            Speed::Fast => 2.0,
        };
        for g in &mut self.glow {
            // A small xorshift: these stars need no better randomness.
            self.seed = self.seed.max(1);
            self.seed ^= self.seed << 13;
            self.seed ^= self.seed >> 17;
            self.seed ^= self.seed << 5;
            *g *= 1.0 - 0.06 * pace;
            if *g < 0.25 && (self.seed % 1000) as f32 <= 25.0 * pace {
                *g = 1.0;
            }
        }
        self.glow.map(|g| mix(light.colors[1], light.colors[0], g))
    }
}

/// Colors of effects that depend only on the scene.
pub fn still(s: &Scene) -> Option<Colors> {
    let c = &s.light.colors;
    Some(match s.light.effect {
        Effect::Heatmap => [aura::heat_color(s.cpu_temp); 4],
        Effect::BatteryLevel => [aura::battery_color(s.battery); 4],
        Effect::GpuColor => [match s.gpu {
            Some(GpuMode::Ultimate) => [255, 0, 0],
            Some(GpuMode::Eco) => [0, 255, 0],
            _ => [255, 255, 0],
        }; 4],
        Effect::Gradient => std::array::from_fn(|i| mix(c[0], c[1], i as f32 / 3.0)),
        Effect::Zones => *c,
        _ => return None,
    })
}

/// Whether the colors change by themselves.
pub fn moves(effect: Effect) -> bool {
    use Effect::*;
    matches!(effect, Breathing | Strobe | ColorCycle | Rainbow | Starry | Music | MusicPulse | Ambient)
}

/// An imitation of an effect at `time` in seconds. Sound and screen colors are made up here.
pub fn preview(s: &Scene, time: f64) -> Colors {
    let c = &s.light.colors;
    let pace = match s.light.speed {
        _ if !s.light.effect.has_speed() => 1.0,
        Speed::Slow => 0.6,
        Speed::Medium => 1.0,
        Speed::Fast => 1.8,
    };
    let t = (time * pace % 3600.0) as f32;
    let wave = |rate: f32, shift: f32| 0.5 + 0.5 * (t * rate + shift).sin();
    let beat = (-(t * 1.9).fract() * 3.0).exp();
    let levels = [beat, wave(5.1, 0.0) * 0.8, wave(7.3, 1.0) * 0.7, wave(9.7, 2.0) * 0.6];
    match s.light.effect {
        Effect::Dark => [[0; 3]; 4],
        Effect::Breathing => {
            let turn = t / 3.5;
            [mix([0; 3], c[turn as usize % 2], (turn.fract() * std::f32::consts::PI).sin().powi(2)); 4]
        }
        Effect::Strobe => [if (t * 1.2).fract() < 0.5 { c[0] } else { [0; 3] }; 4],
        Effect::ColorCycle => [bright((t / 8.0).fract(), 1.0); 4],
        Effect::Rainbow => std::array::from_fn(|i| bright((t / 5.0 + i as f32 / 4.0).fract(), 1.0)),
        Effect::Starry => [0.0, 0.55, 0.25, 0.8].map(|shift| mix(c[1], c[0], (-(t / 2.8 + shift).fract() * 4.5).exp())),
        Effect::Music => music(c[0], levels),
        Effect::MusicPulse => pulse(c[0], levels),
        Effect::Ambient => std::array::from_fn(|i| bright((t / 20.0 + i as f32 * 0.09).fract(), 0.85)),
        _ => still(s).unwrap_or([c[0]; 4]),
    }
}

fn paint(shared: &Shared) {
    let mut canvas = None;
    let mut listener = Listener::default();
    let mut stars = Stars { seed: std::process::id(), ..Default::default() };
    let mut adaptive: Option<Colors> = None;
    let mut last: Option<((Colors, [bool; 2]), Instant)> = None;
    while shared.running.load(Ordering::Relaxed) {
        let scene = *shared.scene.lock().unwrap_or_else(|e| e.into_inner());
        let base = scene.light.colors[0];
        let (colors, wait) = match scene.light.effect {
            Effect::Music => (music(base, listener.levels()), 33),
            Effect::MusicPulse => (pulse(base, listener.levels()), 33),
            Effect::Starry => (stars.next(&scene.light), 40),
            Effect::Ambient => {
                let now = display::screen_colors();
                // Glide to the new colors, so cuts in a film do not flicker.
                let next = adaptive.map_or(now, |old| std::array::from_fn(|i| mix(old[i], now[i], 0.5)));
                adaptive = Some(next);
                (next, 100)
            }
            _ => match still(&scene) {
                Some(colors) => (colors, 100),
                None => return,
            },
        };
        set_now(Some(colors));
        let on = [scene.light.states.awake, scene.light.other_states().awake];
        // Repeated now and then, because the keyboard forgets its colors when the laptop sleeps.
        let due = last.is_none_or(|(c, at)| c != (colors, on) || at.elapsed() > Duration::from_secs(3));
        if due {
            if canvas.is_none() || last.is_some_and(|(_, at)| at.elapsed() > Duration::from_secs(10)) {
                canvas = match Canvas::open() {
                    Ok(c) => Some(c),
                    Err(e) => {
                        *shared.error.lock().unwrap_or_else(|e| e.into_inner()) = Some(e);
                        // Come back after sleep, without holding up a stop.
                        (0..20).take_while(|_| shared.running.load(Ordering::Relaxed)).for_each(|_| thread::sleep(Duration::from_millis(100)));
                        continue;
                    }
                };
            }
            match canvas.as_ref().map(|c| c.show(&colors, on)) {
                Some(Ok(())) => last = Some(((colors, on), Instant::now())),
                _ => canvas = None,
            }
        }
        thread::sleep(Duration::from_millis(wait.max(canvas.as_ref().map_or(0, Canvas::pace_ms))));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(effect: Effect) -> Scene {
        let colors = [[255, 0, 0], [0, 0, 255], [0, 255, 0], [9, 9, 9]];
        Scene { light: Lighting { effect, colors, ..Default::default() }, cpu_temp: 95, battery: 100, gpu: Some(GpuMode::Eco) }
    }

    #[test]
    fn colors_convert_both_ways() {
        for (c, h) in [([255, 0, 0], 0.0), ([0, 255, 0], 1.0 / 3.0), ([0, 0, 255], 2.0 / 3.0)] {
            assert!((hue(c) - h).abs() < 0.001);
            assert_eq!(bright(h, 1.0), c);
        }
        assert_eq!(bright(0.4, 0.0), [0; 3]);
    }

    #[test]
    fn effects_show_what_they_promise() {
        assert_eq!(still(&scene(Effect::Gradient)).unwrap()[3], [0, 0, 255]);
        assert_eq!(still(&scene(Effect::GpuColor)).unwrap()[0], [0, 255, 0]);
        assert_eq!(still(&scene(Effect::Heatmap)).unwrap()[0], [255, 0, 0]);
        assert_eq!(music([255, 0, 0], [1.0, 0.0, 0.0, 0.0]), [[255, 0, 0], [0; 3], [0; 3], [0; 3]]);
        assert_eq!(pulse([200, 100, 0], [1.0; 4])[2], [200, 100, 0]);
        for e in Effect::ALL.into_iter().filter(|e| e.is_live()) {
            let moving = matches!(e, Effect::Music | Effect::MusicPulse | Effect::Starry | Effect::Ambient);
            assert_eq!(still(&scene(e)).is_none(), moving, "{e:?}");
        }
        for e in Effect::ALL {
            let shown: std::collections::HashSet<Colors> = (0..200).map(|i| preview(&scene(e), i as f64 / 20.0)).collect();
            assert_eq!(shown.len() > 1, moves(e), "{e:?}");
        }
        assert_eq!(preview(&scene(Effect::Static), 3.0), [[255, 0, 0]; 4]);
        let mut stars = Stars { seed: 7, ..Default::default() };
        let light = scene(Effect::Starry).light;
        assert!((0..500).any(|_| stars.next(&light).contains(&[255, 0, 0])));
    }
}
