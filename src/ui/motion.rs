//! Movement in the window. It follows the Windows setting "Animation effects".
use eframe::egui::{Context, Id, Response, Ui};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW};

static STILL: AtomicBool = AtomicBool::new(false);

pub fn install(ctx: &Context) {
    let mut on = 1i32;
    let read = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut on).cast(), 0) };
    STILL.store(read != 0 && on == 0, Relaxed);
    let time = if STILL.load(Relaxed) { 0.0 } else { 0.12 };
    ctx.all_styles_mut(|s| s.animation_time = time);
}

/// Moves toward `target`, fast at first and then slower. `rate` is the speed and `close` counts as arrived.
pub fn glide(ctx: &Context, id: Id, target: f32, rate: f32, close: f32) -> f32 {
    let now = ctx.data(|d| d.get_temp::<f32>(id)).unwrap_or(target);
    let next = if STILL.load(Relaxed) || (target - now).abs() <= close {
        target
    } else {
        ctx.request_repaint();
        now + (target - now) * (1.0 - (-rate * ctx.input(|i| i.stable_dt).min(0.05)).exp())
    };
    ctx.data_mut(|d| d.insert_temp(id, next));
    next
}
/// For readings that change every second: fewer frames, and none for small changes, to spare the processor.
pub fn drift(ctx: &Context, id: Id, target: f32) -> f32 {
    let now = ctx.data(|d| d.get_temp::<f32>(id)).unwrap_or(target);
    let next = if STILL.load(Relaxed) || (target - now).abs() <= 0.012 {
        target
    } else {
        ctx.request_repaint_after(std::time::Duration::from_millis(33));
        now + (target - now) * (1.0 - (-14.0 * ctx.input(|i| i.unstable_dt).clamp(0.0, 0.05)).exp())
    };
    put(ctx, id, next)
}
/// Seconds for things that keep moving, at about 30 frames a second.
/// It stands still while another app is in front, to save power.
pub fn clock(ctx: &Context) -> f64 {
    let id = Id::unique("clock");
    let (time, last_frame, count) = ctx.data(|d| d.get_temp::<(f64, f64, u64)>(id)).unwrap_or((0.0, 0.0, u64::MAX));
    let (now, focused, frame) = (ctx.input(|i| i.time), ctx.input(|i| i.focused), ctx.cumulative_frame_nr());
    if frame == count {
        return time;
    }
    let run = focused && !STILL.load(Relaxed);
    let time = if run { time + (now - last_frame).clamp(0.0, 0.1) } else { time };
    ctx.data_mut(|d| d.insert_temp(id, (time, now, frame)));
    time
}
/// Asks for the next frame of something that uses `clock`.
pub fn keep_moving(ctx: &Context) {
    if ctx.input(|i| i.focused) && !STILL.load(Relaxed) {
        ctx.request_repaint_after(std::time::Duration::from_millis(33));
    }
}
/// The angle of a fan. It turns slower than the real one, in proportion to its speed.
pub fn spin(ctx: &Context, id: Id, rpm: u32) -> f32 {
    let time = clock(ctx);
    let (angle, last) = ctx.data(|d| d.get_temp::<(f32, f64)>(id)).unwrap_or((0.0, time));
    let angle = (angle + rpm as f32 / 3000.0 * 5.0 * (time - last).clamp(0.0, 0.1) as f32) % std::f32::consts::TAU;
    ctx.data_mut(|d| d.insert_temp(id, (angle, time)));
    if rpm > 0 {
        keep_moving(ctx);
    }
    angle
}
/// Between 0 and 1.
pub fn ease(ctx: &Context, id: Id, on: bool) -> f32 {
    glide(ctx, id, on as u8 as f32, 16.0, 0.01)
}
/// Jumps to a value; the next `glide` starts there.
pub fn put(ctx: &Context, id: Id, value: f32) -> f32 {
    ctx.data_mut(|d| d.insert_temp(id, value));
    value
}

/// How strongly a control is lit by the mouse or the keyboard focus.
pub fn heat(ui: &Ui, response: &Response) -> f32 {
    ease(ui.ctx(), response.id.with("heat"), ui.is_enabled() && (response.hovered() || response.has_focus()))
}
pub fn press(ui: &Ui, response: &Response) -> f32 {
    glide(ui.ctx(), response.id.with("press"), response.is_pointer_button_down_on() as u8 as f32, 30.0, 0.02)
}

/// Goes from 0 to 1 each time `key` changes.
pub fn enter(ctx: &Context, id: Id, key: impl std::hash::Hash + std::fmt::Debug) -> f32 {
    const TIME: f64 = 0.22;
    let (key, now) = (Id::unique(key), ctx.input(|i| i.time));
    let (seen, since) = ctx.data(|d| d.get_temp::<(Id, f64)>(id)).unwrap_or((key, now - TIME));
    let since = if seen == key { since } else { now };
    ctx.data_mut(|d| d.insert_temp(id, (key, since)));
    let t = ((now - since) / TIME).clamp(0.0, 1.0) as f32;
    if t >= 1.0 || STILL.load(Relaxed) {
        return 1.0;
    }
    ctx.request_repaint();
    1.0 - (1.0 - t).powi(3)
}
/// What follows in `ui` fades in when `key` changes.
pub fn reveal(ui: &mut Ui, id: Id, key: impl std::hash::Hash + std::fmt::Debug) {
    let t = enter(ui.ctx(), id, key);
    if t < 1.0 {
        ui.multiply_opacity(t);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::RawInput;

    /// Runs `step` in frames 10 ms apart.
    fn frames(ctx: &Context, count: usize, start: f64, mut step: impl FnMut(&Context) -> f32) -> Vec<f32> {
        let mut out = vec![];
        for i in 0..count {
            let input = RawInput { time: Some(start + i as f64 * 0.01), focused: true, ..Default::default() };
            ctx.run_ui(input, |ui| out.push(step(ui.ctx()))).drop_without_applying_deltas();
        }
        out
    }

    #[test]
    fn values_move_smoothly_and_arrive() {
        let ctx = Context::default();
        let id = Id::unique("v");
        for (start, calm) in [(1.0, false), (5.0, true)] {
            let go = |to: f32| move |ctx: &Context| if calm { drift(ctx, id, to) } else { glide(ctx, id, to, 16.0, 0.01) };
            put(&ctx, id, 0.0);
            let path = frames(&ctx, 100, start, go(1.0));
            assert!(path.windows(2).all(|w| w[0] <= w[1]) && path[1] < 0.9, "{path:?}");
            assert_eq!(path.last(), Some(&1.0));
        }
    }

    #[test]
    fn fans_turn_only_when_they_run() {
        let ctx = Context::default();
        let turn = |rpm, start| frames(&ctx, 20, start, |c| spin(c, Id::unique(rpm), rpm));
        assert!(turn(0, 1.0).iter().all(|a| *a == 0.0));
        let path = turn(3000, 2.0);
        assert!(path.windows(2).skip(1).all(|w| w[0] < w[1]), "{path:?}");
    }

    #[test]
    fn a_new_page_fades_in_once() {
        let ctx = Context::default();
        let id = Id::unique("p");
        assert_eq!(frames(&ctx, 2, 1.0, |c| enter(c, id, 1)), [1.0, 1.0]);
        let shown = frames(&ctx, 40, 2.0, |c| enter(c, id, 2));
        assert!(shown[0] == 0.0 && shown[5] > 0.0 && shown[5] < 1.0 && shown[39] == 1.0, "{shown:?}");
    }
}
