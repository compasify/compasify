//! Outlines of the shapes and picture frames, drawn to fit any box.

use std::f64::consts::PI;
use std::fmt::Write;

use crate::svg::num;

/// Shapes with a formula of their own, then those drawn in a box of 100 by 100.
const SPECIAL: &[&str] = &[
    "rect", "pill", "ellipse", "ring", "star", "star4", "star6", "star8", "burst", "badge", "pentagon", "hexagon",
    "octagon", "arch", "gear",
];

const DRAWN: &[(&str, &str)] = &[
    ("triangle", "M50 0L100 100L0 100Z"),
    ("triangle_down", "M0 0L100 0L50 100Z"),
    ("right_triangle", "M0 0L100 100L0 100Z"),
    ("diamond", "M50 0L100 50L50 100L0 50Z"),
    ("parallelogram", "M25 0L100 0L75 100L0 100Z"),
    ("trapezoid", "M20 0L80 0L100 100L0 100Z"),
    ("slant_left", "M0 0L100 0L100 100L25 100Z"),
    ("slant_right", "M0 0L75 0L100 100L0 100Z"),
    (
        "cross",
        "M33 0L67 0L67 33L100 33L100 67L67 67L67 100L33 100L33 67L0 67L0 33L33 33Z",
    ),
    ("arrow_right", "M0 28L60 28L60 0L100 50L60 100L60 72L0 72Z"),
    ("arrow_left", "M100 28L40 28L40 0L0 50L40 100L40 72L100 72Z"),
    ("arrow_up", "M28 100L28 40L0 40L50 0L100 40L72 40L72 100Z"),
    ("arrow_down", "M28 0L28 60L0 60L50 100L100 60L72 60L72 0Z"),
    (
        "arrow_both",
        "M0 50L25 0L25 28L75 28L75 0L100 50L75 100L75 72L25 72L25 100Z",
    ),
    ("chevron", "M0 0L75 0L100 50L75 100L0 100L25 50Z"),
    ("tag", "M0 0L78 0L100 50L78 100L0 100Z"),
    ("flag", "M0 0L100 0L80 50L100 100L0 100Z"),
    ("ribbon", "M0 0L100 0L85 50L100 100L0 100L15 50Z"),
    ("bookmark", "M0 0L100 0L100 100L50 75L0 100Z"),
    ("lightning", "M58 0L10 58L45 58L35 100L90 38L54 38Z"),
    (
        "heart",
        "M50 100C20 75 0 55 0 30C0 12 13 0 28 0C38 0 46 6 50 15C54 6 62 0 72 0C87 0 100 12 100 30C100 55 80 75 50 100Z",
    ),
    (
        "drop",
        "M50 0C62 25 90 42 90 66C90 86 72 100 50 100C28 100 10 86 10 66C10 42 38 25 50 0Z",
    ),
    (
        "cloud",
        "M25 100C10 100 0 88 0 73C0 59 9 48 21 46C22 24 36 8 54 8C69 8 81 19 85 34C94 38 100 50 100 66C100 86 90 100 76 100Z",
    ),
    (
        "speech",
        "M8 0L92 0C97 0 100 4 100 10L100 66C100 72 97 76 92 76L42 76L22 100L24 76L8 76C3 76 0 72 0 66L0 10C0 4 3 0 8 0Z",
    ),
    (
        "speech_round",
        "M50 0C78 0 100 17 100 40C100 63 78 80 50 80C44 80 38 79 33 78L12 100L16 71C6 63 0 52 0 40C0 17 22 0 50 0Z",
    ),
    (
        "shield",
        "M50 0C65 9 82 13 100 13L100 48C100 74 78 92 50 100C22 92 0 74 0 48L0 13C18 13 35 9 50 0Z",
    ),
    ("leaf", "M0 0L50 0C78 0 100 22 100 50L100 100L50 100C22 100 0 78 0 50Z"),
    (
        "petal",
        "M50 0C78 0 100 22 100 50C100 78 78 100 50 100L0 100L0 50C0 22 22 0 50 0Z",
    ),
    ("half_circle", "M0 100C0 45 22 0 50 0C78 0 100 45 100 100Z"),
    ("quarter_circle", "M0 0C55 0 100 45 100 100L0 100Z"),
    (
        "crescent",
        "M65 0C30 6 5 26 5 52C5 79 32 100 66 100C78 100 88 97 96 92C62 90 40 74 40 50C40 28 52 10 65 0Z",
    ),
    ("wave", "M0 20C17 -5 33 -5 50 20C67 45 83 45 100 20L100 100L0 100Z"),
    ("wave_top", "M0 0L100 0L100 75C80 105 65 100 50 80C35 60 20 60 0 85Z"),
    (
        "blob1",
        "M58 2C78 6 97 22 99 46C101 70 86 92 62 98C38 104 12 94 3 71C-5 49 6 26 22 13C33 4 45 -1 58 2Z",
    ),
    (
        "blob2",
        "M42 3C62 -5 83 6 93 24C103 43 100 67 86 83C71 99 45 103 25 94C6 85 -3 62 1 41C5 22 24 10 42 3Z",
    ),
    (
        "blob3",
        "M30 4C47 -4 59 8 74 11C92 15 102 32 99 51C96 68 86 76 77 87C66 101 45 103 30 93C15 83 3 71 1 53C-2 32 12 12 30 4Z",
    ),
    (
        "flower",
        "M50 27C38 -9 -3 9 14 36C-16 45 -4 90 32 80C34 112 82 106 74 76C108 78 110 32 78 34C92 2 52 -10 50 27Z",
    ),
    (
        "ticket",
        "M0 0L100 0L100 35C92 35 86 42 86 50C86 58 92 65 100 65L100 100L0 100L0 65C8 65 14 58 14 50C14 42 8 35 0 35Z",
    ),
    ("notched", "M12 0L88 0L100 12L100 88L88 100L12 100L0 88L0 12Z"),
    ("corner", "M0 0L100 0L100 30L30 30L30 100L0 100Z"),
];

pub fn names() -> impl Iterator<Item = &'static str> {
    SPECIAL.iter().copied().chain(DRAWN.iter().map(|(name, _)| *name))
}

pub fn exists(name: &str) -> bool {
    names().any(|known| known == name)
}

/// The outline of `name` filling a box of `w` by `h`; an unknown shape is a rectangle.
pub fn outline(name: &str, w: f64, h: f64, radius: f64) -> String {
    match name {
        "pill" => rounded(w, h, w.min(h) / 2.0),
        "ellipse" => ellipse(w / 2.0, h / 2.0, w / 2.0, h / 2.0),
        // The hole is drawn too and left open by the even-odd rule.
        "ring" => {
            let hole = 1.0 - (if radius > 0.0 { radius } else { 25.0 }).clamp(2.0, 98.0) / 50.0;
            ellipse(w / 2.0, h / 2.0, w / 2.0, h / 2.0) + &ellipse(w / 2.0, h / 2.0, w / 2.0 * hole, h / 2.0 * hole)
        }
        "star" => spikes(5, 0.4, w, h),
        "star4" => spikes(4, 0.35, w, h),
        "star6" => spikes(6, 0.58, w, h),
        "star8" => spikes(8, 0.6, w, h),
        "burst" => spikes(16, 0.78, w, h),
        "badge" => spikes(24, 0.9, w, h),
        "pentagon" => spikes_or_corners(5, w, h),
        "hexagon" => format!(
            "M{} 0L{} 0L{} {}L{} {}L{} {}L0 {}Z",
            num(w * 0.25),
            num(w * 0.75),
            num(w),
            num(h / 2.0),
            num(w * 0.75),
            num(h),
            num(w * 0.25),
            num(h),
            num(h / 2.0)
        ),
        "octagon" => {
            let cut = 0.293;
            scaled(
                &format!(
                    "M{a} 0L{b} 0L100 {a}L100 {b}L{b} 100L{a} 100L0 {b}L0 {a}Z",
                    a = cut * 100.0,
                    b = (1.0 - cut) * 100.0
                ),
                w,
                h,
            )
        }
        "arch" => {
            let top = (w / 2.0).min(h);
            format!(
                "M0 {}L0 {t}A{r} {t} 0 0 1 {w} {t}L{w} {}Z",
                num(h),
                num(h),
                t = num(top),
                r = num(w / 2.0),
                w = num(w)
            )
        }
        "gear" => gear(w, h),
        _ => match DRAWN.iter().find(|(known, _)| *known == name) {
            Some((_, d)) => scaled(d, w, h),
            None => rounded(w, h, radius),
        },
    }
}

/// Where text fits inside a shape, as fractions of the box to leave free: left, top, right, bottom.
pub fn text_margins(name: &str) -> [f64; 4] {
    match name {
        "triangle" => [0.25, 0.45, 0.25, 0.04],
        "triangle_down" => [0.25, 0.04, 0.25, 0.45],
        "ellipse" | "ring" | "blob1" | "blob2" | "blob3" | "badge" | "burst" | "drop" => [0.15, 0.15, 0.15, 0.15],
        "diamond" => [0.25, 0.25, 0.25, 0.25],
        "star" | "star6" | "star8" | "gear" | "flower" => [0.24, 0.28, 0.24, 0.24],
        "star4" => [0.33, 0.33, 0.33, 0.33],
        "heart" => [0.16, 0.12, 0.16, 0.3],
        "speech" => [0.0, 0.0, 0.0, 0.24],
        "speech_round" => [0.12, 0.1, 0.12, 0.28],
        "chevron" => [0.25, 0.0, 0.2, 0.0],
        "arrow_right" => [0.0, 0.28, 0.2, 0.28],
        "arrow_left" => [0.2, 0.28, 0.0, 0.28],
        "arrow_both" | "ribbon" | "ticket" | "parallelogram" | "hexagon" => [0.16, 0.0, 0.16, 0.0],
        "tag" | "flag" => [0.0, 0.0, 0.2, 0.0],
        "cloud" => [0.12, 0.25, 0.12, 0.08],
        "shield" | "pentagon" => [0.1, 0.15, 0.1, 0.2],
        _ => [0.0; 4],
    }
}

fn rounded(w: f64, h: f64, radius: f64) -> String {
    let r = radius.clamp(0.0, w.min(h) / 2.0);
    if r == 0.0 {
        return format!("M0 0H{}V{}H0Z", num(w), num(h));
    }
    format!(
        "M{r} 0H{}A{r} {r} 0 0 1 {w} {r}V{}A{r} {r} 0 0 1 {} {h}H{r}A{r} {r} 0 0 1 0 {}V{r}A{r} {r} 0 0 1 {r} 0Z",
        num(w - r),
        num(h - r),
        num(w - r),
        num(h - r),
        r = num(r),
        w = num(w),
        h = num(h),
    )
}

pub fn ellipse(cx: f64, cy: f64, rx: f64, ry: f64) -> String {
    format!(
        "M{} {cy}A{rx} {ry} 0 1 1 {} {cy}A{rx} {ry} 0 1 1 {} {cy}Z",
        num(cx - rx),
        num(cx + rx),
        num(cx - rx),
        cy = num(cy),
        rx = num(rx),
        ry = num(ry),
    )
}

fn polygon(points: impl Iterator<Item = (f64, f64)>, w: f64, h: f64) -> String {
    let points: Vec<(f64, f64)> = points.collect();
    // Points on a circle leave gaps in the box; stretching them lets the shape fill it.
    let edge = |pick: fn(&(f64, f64)) -> f64| {
        points
            .iter()
            .map(pick)
            .fold((f64::MAX, f64::MIN), |(low, high), value| {
                (low.min(value), high.max(value))
            })
    };
    let (left, right) = edge(|point| point.0);
    let (top, bottom) = edge(|point| point.1);
    let mut d = String::new();
    for (index, (x, y)) in points.iter().enumerate() {
        let _ = write!(
            d,
            "{}{} {}",
            if index == 0 { 'M' } else { 'L' },
            num((x - left) / (right - left) * w),
            num((y - top) / (bottom - top) * h)
        );
    }
    d + "Z"
}

fn on_circle(turn: f64, distance: f64) -> (f64, f64) {
    let angle = turn * 2.0 * PI - PI / 2.0;
    (angle.cos() * distance, angle.sin() * distance)
}

fn spikes(count: usize, inner: f64, w: f64, h: f64) -> String {
    polygon(
        (0..count * 2).map(|index| {
            on_circle(
                index as f64 / (count * 2) as f64,
                if index % 2 == 0 { 1.0 } else { inner },
            )
        }),
        w,
        h,
    )
}

fn spikes_or_corners(count: usize, w: f64, h: f64) -> String {
    polygon(
        (0..count).map(|index| on_circle(index as f64 / count as f64, 1.0)),
        w,
        h,
    )
}

fn gear(w: f64, h: f64) -> String {
    let teeth = 10;
    let mut points = Vec::new();
    for tooth in 0..teeth {
        for (part, distance) in [(0.0, 0.78), (0.18, 1.0), (0.5, 1.0), (0.68, 0.78)] {
            points.push(on_circle((f64::from(tooth) + part) / f64::from(teeth), distance));
        }
    }
    polygon(points.into_iter(), w, h) + &ellipse(w / 2.0, h / 2.0, w * 0.17, h * 0.17)
}

/// Stretches a path drawn in a box of 100 by 100. It may only use M, L, C and Z.
fn scaled(d: &str, w: f64, h: f64) -> String {
    let mut out = String::with_capacity(d.len());
    let mut is_x = true;
    let mut number = String::new();
    let mut flush = |number: &mut String, out: &mut String| {
        if let Ok(value) = number.parse::<f64>() {
            if !is_x || out.ends_with(|ch: char| ch.is_ascii_digit()) {
                out.push(' ');
            }
            out.push_str(&num(value / 100.0 * if is_x { w } else { h }));
            is_x = !is_x;
        }
        number.clear();
    };
    for ch in d.chars() {
        if ch.is_ascii_digit() || matches!(ch, '.' | '-') {
            number.push(ch);
        } else {
            flush(&mut number, &mut out);
            if ch.is_ascii_alphabetic() {
                out.push(ch);
            }
        }
    }
    flush(&mut number, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_stretch_to_their_box() {
        assert_eq!(outline("triangle", 50.0, 200.0, 0.0), "M25 0L50 200L0 200Z");
        assert_eq!(outline("rect", 10.0, 20.0, 0.0), "M0 0H10V20H0Z");
        assert!(outline("rect", 10.0, 20.0, 99.0).contains("A5 5"));
        assert_eq!(outline("nothing", 10.0, 20.0, 0.0), "M0 0H10V20H0Z");
        for name in names() {
            assert!(outline(name, 120.0, 80.0, 0.0).ends_with('Z'), "{name}");
        }
    }
}
