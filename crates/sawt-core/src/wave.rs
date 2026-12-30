//! The shapes a voice can take. Pure geometry: the Windows widget, the settings preview and a phone
//! keyboard can all draw the same thing.
use std::f32::consts::{PI, TAU};

/// What the voice is doing right now.
pub struct Voice<'a> {
    /// Recent loudness, newest first, about 34 values a second.
    pub history: &'a [f32],
    pub energy: f32,
    /// Seconds since the recording began.
    pub time: f32,
    /// The model is thinking: show progress instead of sound.
    pub working: bool,
    /// The user asked the system for less motion.
    pub calm: bool,
}

pub enum Form {
    Polygon(Vec<(f32, f32)>),
    /// Vertical bar with round ends, centred on y = 0.
    Bar { x: f32, half_width: f32, half_height: f32 },
    /// Rhombic dot, centred on y = 0.
    Dot { x: f32, r: f32 },
}

pub struct Shape {
    pub form: Form,
    pub alpha: f32,
    /// 0 = accent colour, 1 = the theme's second colour.
    pub tint: f32,
}

pub const STYLES: [&str; 5] = ["silk", "pulse", "flow", "nuqta", "kashida"];

fn at(history: &[f32], t: f32) -> f32 {
    let pos = t.clamp(0.0, 1.0) * history.len().saturating_sub(1) as f32;
    let i = pos as usize;
    let a = history.get(i).copied().unwrap_or(0.0);
    a + (history.get(i + 1).copied().unwrap_or(a) - a) * pos.fract()
}

/// Full in the middle, nothing at both ends.
fn bell(t: f32) -> f32 {
    (PI * t).sin().max(0.0).powf(1.25)
}

/// A soft bump sweeping along the line while the model works.
fn sweep(v: &Voice, t: f32) -> f32 {
    if !v.working || v.calm {
        return 0.0;
    }
    let d = t - ((v.time * 0.85).fract() * 1.3 - 0.15);
    (-d * d * 90.0).exp()
}

/// Draws into a box `w` wide and `h` high; x runs from 0 to `w`, y is relative to the middle.
pub fn draw(style: &str, v: &Voice, w: f32, h: f32) -> Vec<Shape> {
    let time = if v.calm { 0.0 } else { v.time };
    match style {
        "pulse" => pulse(v, time, w, h),
        "flow" => flow(v, w, h),
        "nuqta" => nuqta(v, w, h),
        "kashida" => kashida(v, time, w, h),
        _ => silk(v, time, w, h),
    }
}

/// Translucent ribbons folding over each other.
fn silk(v: &Voice, time: f32, w: f32, h: f32) -> Vec<Shape> {
    let n = 72;
    let a = v.energy.powf(0.6);
    let curve = |t: f32, k: f32, speed: f32, shift: f32, amp: f32| {
        let swell = a * amp + 0.10 * sweep(v, t);
        ((t * k - time * speed + shift).sin() * 0.72 + (t * k * 1.9 + time * speed * 0.6 + shift * 2.0).sin() * 0.28) * swell * bell(t) * h * 0.5
    };
    let mut out = Vec::new();
    //        waves, speed, shift, twist, height, alpha, tint
    for (k, s, p, twist, amp, alpha, tint) in [(7.0, 3.1, 0.0, 1.5, 1.0, 0.34, 1.0), (8.6, -2.5, 2.1, 1.25, 0.86, 0.40, 0.45), (10.4, 3.9, 4.0, 0.9, 0.66, 0.62, 0.0)] {
        let edge = |i: usize, turn: f32, side: f32| {
            let t = i as f32 / n as f32;
            (t * w, curve(t, k, s, p + turn, amp) + side * 0.5)
        };
        let mut pts: Vec<_> = (0..=n).map(|i| edge(i, 0.0, -1.0)).collect();
        pts.extend((0..=n).rev().map(|i| edge(i, twist, 1.0)));
        out.push(Shape { form: Form::Polygon(pts), alpha, tint });
    }
    // A bright thread keeps the shape readable, and is all that remains in silence.
    let thread = |i: usize, side: f32| {
        let t = i as f32 / n as f32;
        let fade = (t * 7.0).min(1.0) * ((1.0 - t) * 7.0).min(1.0);
        (t * w, curve(t, 10.4, 3.9, 4.0, 0.66) + side * (0.35 + 0.55 * fade + 1.5 * sweep(v, t)))
    };
    let mut pts: Vec<_> = (0..=n).map(|i| thread(i, -1.0)).collect();
    pts.extend((0..=n).rev().map(|i| thread(i, 1.0)));
    out.push(Shape { form: Form::Polygon(pts), alpha: 1.0, tint: 0.0 });
    out
}

/// Bars that beat together from the middle outwards.
fn pulse(v: &Voice, time: f32, w: f32, h: f32) -> Vec<Shape> {
    let n = (w / 7.0).floor().max(3.0) as usize;
    (0..n)
        .map(|i| {
            let t = (i as f32 + 0.5) / n as f32;
            let seed = (i as f32 * 12.9898).sin() * 43_758.547;
            let seed = seed - seed.floor();
            // The voice reaches the outer bars a moment later than the middle ones.
            let a = at(v.history, (t - 0.5).abs() * 0.22).max(v.energy * 0.35);
            let beat = 0.5 + 0.5 * (time * (5.0 + seed * 6.0) + seed * TAU).sin();
            let half = 1.7 + a * (0.22 + 0.78 * bell(t)) * (0.4 + 0.6 * beat) * (h * 0.5 - 4.0) + 4.0 * sweep(v, t);
            Shape { form: Form::Bar { x: t * w, half_width: 1.7, half_height: half }, alpha: 0.55 + 0.45 * bell(t), tint: (t - 0.5).abs() * 1.5 }
        })
        .collect()
}

/// A recorder's trace: what was just said moves from right to left and fades.
fn flow(v: &Voice, w: f32, h: f32) -> Vec<Shape> {
    let n = (w / 5.0).floor().max(3.0) as usize;
    (0..n)
        .map(|i| {
            let age = (i as f32 + 0.5) / n as f32;
            let half = 1.2 + at(v.history, age).powf(1.25) * (h * 0.5 - 4.0) + 3.5 * sweep(v, 1.0 - age);
            Shape { form: Form::Bar { x: w * (1.0 - age), half_width: 1.2, half_height: half }, alpha: 1.0 - 0.72 * age, tint: age * 0.8 }
        })
        .collect()
}

/// Calligraphic dots rippling out from the middle.
fn nuqta(v: &Voice, w: f32, h: f32) -> Vec<Shape> {
    let n = ((w / 13.0) as usize) | 1;
    (0..n)
        .map(|i| {
            let t = (i as f32 + 0.5) / n as f32;
            let far = (t - 0.5).abs() * 2.0;
            let r = 1.9 + at(v.history, far * 0.4) * (h * 0.17) * (1.0 - far * 0.55) + 2.6 * sweep(v, t);
            Shape { form: Form::Dot { x: t * w, r }, alpha: 1.0 - far * 0.45, tint: far }
        })
        .collect()
}

/// One pen stroke, straight in silence, like the stretch in صـــوت.
fn kashida(v: &Voice, time: f32, w: f32, h: f32) -> Vec<Shape> {
    let n = 96;
    let (mut top, mut bottom) = (Vec::new(), Vec::new());
    for i in 0..=n {
        let t = i as f32 / n as f32; // 0 at the right end, where the voice enters
        let a = at(v.history, t);
        let ends = (t * 9.0).min(1.0) * ((1.0 - t) * 5.0).min(1.0);
        let y = ((t * 24.0 - time * 9.0).sin() * 0.75 + (t * 10.0 - time * 5.4).sin() * 0.4) * a * h * 0.27 * ends;
        let half = (0.9 + a * h * 0.065 * ends + 2.2 * sweep(v, 1.0 - t)) * (0.35 + 0.65 * ends);
        top.push((w * (1.0 - t), y - half));
        bottom.push((w * (1.0 - t), y + half));
    }
    top.extend(bottom.into_iter().rev());
    vec![Shape { form: Form::Polygon(top), alpha: 1.0, tint: 0.0 }]
}

/// A believable speech envelope for previews: syllables, words and pauses.
pub fn sample_level(time: f32) -> f32 {
    let syllable = (0.7 + 0.3 * (time * 15.0).sin()) * (0.75 + 0.25 * (time * 5.3 + 1.0).sin());
    let word = (time * 2.1).sin() * 0.5 + (time * 1.3 + 0.7).sin() * 0.5;
    (syllable * (word * 1.4 + 0.8).clamp(0.0, 1.0)).clamp(0.0, 0.95)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_style_stays_inside_its_box_and_rests_in_silence() {
        for style in STYLES {
            for loud in [0.0, 1.0] {
                for step in 0..40 {
                    let history = [loud; 64];
                    let v = Voice { history: &history, energy: loud, time: step as f32 * 0.13, working: false, calm: false };
                    let reach = draw(style, &v, 228.0, 54.0).iter().map(|s| match &s.form {
                        Form::Polygon(p) => p.iter().map(|p| p.1.abs()).fold(0.0, f32::max),
                        Form::Bar { half_height, .. } => *half_height,
                        Form::Dot { r, .. } => *r,
                    }).fold(0.0, f32::max);
                    assert!(reach <= 27.0, "{style} at {loud}: {reach}");
                    assert!(if loud == 0.0 { reach < 2.5 } else { reach > 8.0 }, "{style} at {loud}: {reach}");
                }
            }
        }
    }
}
