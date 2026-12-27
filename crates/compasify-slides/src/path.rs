//! Outlines: SVG path data on one side, drawing commands of Office on the other.

use std::f64::consts::{FRAC_PI_2, PI};
use std::fmt::Write;

use crate::xml::Node;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Move(f64, f64),
    Line(f64, f64),
    Curve([f64; 6]),
    Close,
}

struct Numbers<'a> {
    rest: &'a [u8],
}

impl Numbers<'_> {
    fn skip(&mut self) {
        while let [b' ' | b',' | b'\n' | b'\t' | b'\r', rest @ ..] = self.rest {
            self.rest = rest;
        }
    }

    fn next(&mut self) -> Option<f64> {
        self.skip();
        let mut end = 0;
        let mut has_dot = false;
        let mut has_exponent = false;
        while let Some(&byte) = self.rest.get(end) {
            let after_exponent = end > 0 && matches!(self.rest[end - 1], b'e' | b'E');
            match byte {
                b'0'..=b'9' => {}
                b'-' | b'+' if end == 0 || after_exponent => {}
                b'.' if !has_dot && !has_exponent => has_dot = true,
                b'e' | b'E' if !has_exponent && end > 0 => has_exponent = true,
                _ => break,
            }
            end += 1;
        }
        let value = std::str::from_utf8(&self.rest[..end]).ok()?.parse().ok()?;
        self.rest = &self.rest[end..];
        Some(value)
    }

    /// The flags of an arc may be written without anything between them.
    fn flag(&mut self) -> Option<bool> {
        self.skip();
        let [first, rest @ ..] = self.rest else { return None };
        self.rest = rest;
        Some(*first == b'1')
    }

    fn has_number(&mut self) -> bool {
        self.skip();
        matches!(self.rest.first(), Some(b'0'..=b'9' | b'-' | b'+' | b'.'))
    }
}

/// Reads path data into moves, lines and curves with places counted from the top left.
pub fn parse(d: &str) -> Option<Vec<Step>> {
    let mut numbers = Numbers { rest: d.as_bytes() };
    let mut steps = Vec::new();
    let (mut x, mut y) = (0.0, 0.0);
    let (mut start_x, mut start_y) = (0.0, 0.0);
    // The last control point, for the short forms that mirror it.
    let mut mirror: Option<(char, f64, f64)> = None;
    loop {
        numbers.skip();
        let Some((&command, rest)) = numbers.rest.split_first() else {
            return Some(steps);
        };
        numbers.rest = rest;
        let command = char::from(command);
        let kind = command.to_ascii_uppercase();
        if kind == 'Z' {
            steps.push(Step::Close);
            (x, y) = (start_x, start_y);
            mirror = None;
            continue;
        }
        let mut is_first = true;
        while is_first || numbers.has_number() {
            let (ox, oy) = if command.is_ascii_lowercase() {
                (x, y)
            } else {
                (0.0, 0.0)
            };
            let point = |numbers: &mut Numbers<'_>| Some((numbers.next()? + ox, numbers.next()? + oy));
            let mirrored = |of: char| match mirror {
                Some((kind, mx, my)) if kind == of => (2.0 * x - mx, 2.0 * y - my),
                _ => (x, y),
            };
            let mut next_mirror = None;
            match kind {
                'M' if is_first => {
                    (x, y) = point(&mut numbers)?;
                    (start_x, start_y) = (x, y);
                    steps.push(Step::Move(x, y));
                }
                'M' | 'L' => {
                    (x, y) = point(&mut numbers)?;
                    steps.push(Step::Line(x, y));
                }
                'H' => {
                    x = numbers.next()? + ox;
                    steps.push(Step::Line(x, y));
                }
                'V' => {
                    y = numbers.next()? + oy;
                    steps.push(Step::Line(x, y));
                }
                'C' | 'S' => {
                    let (ax, ay) = if kind == 'C' {
                        point(&mut numbers)?
                    } else {
                        mirrored('C')
                    };
                    let (bx, by) = point(&mut numbers)?;
                    (x, y) = point(&mut numbers)?;
                    steps.push(Step::Curve([ax, ay, bx, by, x, y]));
                    next_mirror = Some(('C', bx, by));
                }
                'Q' | 'T' => {
                    let (qx, qy) = if kind == 'Q' {
                        point(&mut numbers)?
                    } else {
                        mirrored('Q')
                    };
                    let (ex, ey) = point(&mut numbers)?;
                    steps.push(Step::Curve([
                        x + (qx - x) * 2.0 / 3.0,
                        y + (qy - y) * 2.0 / 3.0,
                        ex + (qx - ex) * 2.0 / 3.0,
                        ey + (qy - ey) * 2.0 / 3.0,
                        ex,
                        ey,
                    ]));
                    (x, y) = (ex, ey);
                    next_mirror = Some(('Q', qx, qy));
                }
                'A' => {
                    let (rx, ry, turn) = (numbers.next()?, numbers.next()?, numbers.next()?);
                    let (large, sweep) = (numbers.flag()?, numbers.flag()?);
                    let end = point(&mut numbers)?;
                    arc((x, y), (rx, ry), turn, (large, sweep), end, &mut steps);
                    (x, y) = end;
                }
                _ => return None,
            }
            mirror = next_mirror;
            is_first = false;
        }
    }
}

/// An arc between two points, as in the implementation notes of SVG.
fn arc(
    (x1, y1): (f64, f64),
    (rx, ry): (f64, f64),
    turn: f64,
    (large, sweep): (bool, bool),
    (x2, y2): (f64, f64),
    steps: &mut Vec<Step>,
) {
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if rx < 1e-9 || ry < 1e-9 {
        steps.push(Step::Line(x2, y2));
        return;
    }
    let (sin, cos) = turn.to_radians().sin_cos();
    let (dx, dy) = ((x1 - x2) / 2.0, (y1 - y2) / 2.0);
    let (px, py) = (cos * dx + sin * dy, -sin * dx + cos * dy);
    let reach = (px / rx).powi(2) + (py / ry).powi(2);
    if reach < 1e-12 {
        return;
    }
    if reach > 1.0 {
        rx *= reach.sqrt();
        ry *= reach.sqrt();
    }
    let below = (rx * py).powi(2) + (ry * px).powi(2);
    let mut factor = (((rx * ry).powi(2) - below) / below).max(0.0).sqrt();
    if large == sweep {
        factor = -factor;
    }
    let (mx, my) = (factor * rx * py / ry, -factor * ry * px / rx);
    let from = ((py - my) / ry).atan2((px - mx) / rx);
    let mut swing = ((-py - my) / ry).atan2((-px - mx) / rx) - from;
    if sweep && swing < 0.0 {
        swing += 2.0 * PI;
    } else if !sweep && swing > 0.0 {
        swing -= 2.0 * PI;
    }
    let center = (
        cos * mx - sin * my + f64::midpoint(x1, x2),
        sin * mx + cos * my + f64::midpoint(y1, y2),
    );
    swing_around(center, (rx, ry), (sin, cos), from, swing, steps);
}

fn swing_around(
    (cx, cy): (f64, f64),
    (rx, ry): (f64, f64),
    (sin, cos): (f64, f64),
    from: f64,
    swing: f64,
    steps: &mut Vec<Step>,
) {
    let count = (swing.abs() / FRAC_PI_2 - 1e-9).ceil().clamp(1.0, 64.0);
    let part = swing / count;
    let handle = 4.0 / 3.0 * (part / 4.0).tan();
    let place = |x: f64, y: f64| (cx + cos * rx * x - sin * ry * y, cy + sin * rx * x + cos * ry * y);
    for index in 0..count as usize {
        let a = from + part * index as f64;
        let b = a + part;
        let (ax, ay) = place(a.cos() - handle * a.sin(), a.sin() + handle * a.cos());
        let (bx, by) = place(b.cos() + handle * b.sin(), b.sin() - handle * b.cos());
        let (x, y) = place(b.cos(), b.sin());
        steps.push(Step::Curve([ax, ay, bx, by, x, y]));
    }
}

/// The path as a `custGeom` for a box of `w` by `h`.
pub fn to_geometry(steps: &[Step], w: f64, h: f64) -> String {
    // Whole numbers are needed, so small drawings are counted in finer steps.
    let scale = 100_000.0 / w.max(h).max(0.001);
    let point = |x: f64, y: f64| {
        format!(
            r#"<a:pt x="{}" y="{}"/>"#,
            (x * scale).round() as i64,
            (y * scale).round() as i64
        )
    };
    let mut out = format!(
        r#"<a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l="0" t="0" r="r" b="b"/><a:pathLst><a:path w="{}" h="{}">"#,
        ((w * scale).round() as i64).max(1),
        ((h * scale).round() as i64).max(1)
    );
    for step in steps {
        let _ = match *step {
            Step::Move(x, y) => write!(out, "<a:moveTo>{}</a:moveTo>", point(x, y)),
            Step::Line(x, y) => write!(out, "<a:lnTo>{}</a:lnTo>", point(x, y)),
            Step::Curve([ax, ay, bx, by, x, y]) => write!(
                out,
                "<a:cubicBezTo>{}{}{}</a:cubicBezTo>",
                point(ax, ay),
                point(bx, by),
                point(x, y)
            ),
            Step::Close => write!(out, "<a:close/>"),
        };
    }
    out + "</a:path></a:pathLst></a:custGeom>"
}

/// The outline of a `custGeom` as path data, with the width and height it is drawn in.
pub fn from_geometry(node: &Node, size: (f64, f64)) -> Option<(String, [f64; 2])> {
    let paths: Vec<&Node> = node.child("pathLst")?.all("path").collect();
    // Without a size of its own a path is counted in the units of the shape.
    let view_of = |path: &Node| {
        let side = |name: &str, of: f64| path.num(name).filter(|side| *side > 0.0).unwrap_or(of);
        (side("w", size.0), side("h", size.1))
    };
    let (vw, vh) = view_of(paths.first()?);
    let mut d = String::new();
    let mut at = (0.0, 0.0);
    for path in paths {
        let (pw, ph) = view_of(path);
        let (sx, sy) = (1000.0 / pw, 1000.0 * vh / vw / ph);
        let write_step = |d: &mut String, step: Step| {
            let number = |value: f64| (value * 100.0).round() / 100.0;
            let _ = match step {
                Step::Move(x, y) => write!(d, "M{} {}", number(x * sx), number(y * sy)),
                Step::Line(x, y) => write!(d, "L{} {}", number(x * sx), number(y * sy)),
                Step::Curve([ax, ay, bx, by, x, y]) => write!(
                    d,
                    "C{} {} {} {} {} {}",
                    number(ax * sx),
                    number(ay * sy),
                    number(bx * sx),
                    number(by * sy),
                    number(x * sx),
                    number(y * sy)
                ),
                Step::Close => write!(d, "Z"),
            };
        };
        for command in &path.children {
            // Names of guides instead of numbers would need their formulas.
            let points: Option<Vec<(f64, f64)>> = command
                .all("pt")
                .map(|point| Some((point.num("x")?, point.num("y")?)))
                .collect();
            let points = points?;
            match (command.name.as_str(), points.as_slice()) {
                ("moveTo", [to]) => {
                    write_step(&mut d, Step::Move(to.0, to.1));
                    at = *to;
                }
                ("lnTo", [to]) => {
                    write_step(&mut d, Step::Line(to.0, to.1));
                    at = *to;
                }
                ("cubicBezTo", [a, b, to]) => {
                    write_step(&mut d, Step::Curve([a.0, a.1, b.0, b.1, to.0, to.1]));
                    at = *to;
                }
                ("quadBezTo", [q, to]) => {
                    write_step(
                        &mut d,
                        Step::Curve([
                            at.0 + (q.0 - at.0) * 2.0 / 3.0,
                            at.1 + (q.1 - at.1) * 2.0 / 3.0,
                            to.0 + (q.0 - to.0) * 2.0 / 3.0,
                            to.1 + (q.1 - to.1) * 2.0 / 3.0,
                            to.0,
                            to.1,
                        ]),
                    );
                    at = *to;
                }
                ("arcTo", _) => {
                    let (rx, ry) = (command.num("wR")?, command.num("hR")?);
                    let from = (command.num("stAng")? / 60_000.0).to_radians();
                    let swing = (command.num("swAng")? / 60_000.0).to_radians();
                    let center = (at.0 - rx * from.cos(), at.1 - ry * from.sin());
                    let mut steps = Vec::new();
                    swing_around(center, (rx, ry), (0.0, 1.0), from, swing, &mut steps);
                    for step in steps {
                        if let Step::Curve([.., x, y]) = step {
                            at = (x, y);
                        }
                        write_step(&mut d, step);
                    }
                }
                ("close", _) => write_step(&mut d, Step::Close),
                _ => {}
            }
        }
    }
    d.starts_with('M')
        .then_some((d, [1000.0, (1000.0 * vh / vw).max(0.001)]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_relative_steps_and_arcs() {
        let steps = parse("m10 10h5v-5l-5 0z").unwrap();
        assert_eq!(
            steps,
            [
                Step::Move(10.0, 10.0),
                Step::Line(15.0, 10.0),
                Step::Line(15.0, 5.0),
                Step::Line(10.0, 5.0),
                Step::Close
            ]
        );
        // Half a circle, with the flags written without spaces.
        let steps = parse("M0 0A5 5 0 0110 0").unwrap();
        assert_eq!(steps.len(), 3);
        let Step::Curve([.., x, y]) = steps[2] else { panic!() };
        assert!((x - 10.0).abs() < 1e-6 && y.abs() < 1e-6);
        let Step::Curve([.., x, y]) = steps[1] else { panic!() };
        assert!((x - 5.0).abs() < 1e-6 && (y + 5.0).abs() < 1e-6);
        assert!(parse("M0 0X").is_none());
    }
}
