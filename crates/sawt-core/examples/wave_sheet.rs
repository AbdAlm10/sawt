//! Prints an SVG contact sheet: every wave style at several moments, in several themes.
use sawt_core::{theme, wave::*};
fn main() {
    let (w, h, gap) = (228.0, 54.0, 14.0);
    let moments = [0.35f32, 0.95, 1.6, 2.3];
    let looks = [(false, "qashani"), (false, "ward"), (true, "nili"), (false, "anbar"), (false, "banafsaj")];
    let mut y = gap;
    println!("<svg xmlns='http://www.w3.org/2000/svg' width='{}' height='{}'><rect width='100%' height='100%' fill='#555'/>", moments.len() as f32 * (w + gap + 20.0) + gap, STYLES.len() as f32 * (h + gap) + gap);
    for (style, (light, id)) in STYLES.iter().zip(looks) {
        let c = theme::resolve(light, id, "");
        let (a, b) = (theme::Rgb::parse(&c.accent).unwrap(), theme::Rgb::parse(&c.second).unwrap());
        for (m, start) in moments.iter().enumerate() {
            let (x, now) = (gap + m as f32 * (w + gap + 20.0), start + 3.0);
            let mut hist = [0f32; 64];
            let (mut e, mut t) = (0.0f32, 0.0f32);
            while t < now {
                let l = sample_level(t);
                e += (l - e) * (1.0 - (-(1.0 / 34.0) * if l > e { 30.0f32 } else { 9.0 }).exp());
                hist.copy_within(0..63, 1);
                hist[0] = e;
                t += 1.0 / 34.0;
            }
            let working = m == 3;
            if working { hist = [0.0; 64]; e = 0.0; }
            println!("<rect x='{x}' y='{y}' width='{}' height='{h}' rx='27' fill='{}'/>", w + 20.0, c.ground);
            for s in draw(style, &Voice { history: &hist, energy: e, time: now, working, calm: false }, w, h) {
                let k = a.mix(b, s.tint.min(1.0));
                let fill = format!("fill='rgb({:.0},{:.0},{:.0})' fill-opacity='{}'", k.0 * 255.0, k.1 * 255.0, k.2 * 255.0, s.alpha);
                let (ox, oy) = (x + 10.0, y + h / 2.0);
                match s.form {
                    Form::Polygon(p) => println!("<polygon {fill} points='{}'/>", p.iter().map(|p| format!("{:.1},{:.1}", p.0 + ox, p.1 + oy)).collect::<Vec<_>>().join(" ")),
                    Form::Bar { x, half_width: q, half_height: v } => println!("<rect {fill} x='{}' y='{}' width='{}' height='{}' rx='{q}'/>", x + ox - q, oy - v, q * 2.0, v * 2.0),
                    Form::Dot { x, r } => println!("<polygon {fill} points='{},{} {},{} {},{} {},{}'/>", x + ox, oy - r, x + ox + r, oy, x + ox, oy + r, x + ox - r, oy),
                }
            }
        }
        y += h + gap;
    }
    println!("</svg>");
}
