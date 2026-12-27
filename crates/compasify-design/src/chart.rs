use std::f64::consts::PI;
use std::fmt::Write;

use crate::fonts::Fonts;
use crate::model::{ChartKind, Element, Run, Series};
use crate::svg::num;
use crate::text::{Base, layout};

/// The colors of series that have none of their own.
pub const PALETTE: &[&str] = &[
    "#4f46e5", "#06b6d4", "#f59e0b", "#ef4444", "#10b981", "#8b5cf6", "#ec4899", "#64748b",
];
const GRID: &str = "#9ca3af";

struct Chart<'a> {
    element: &'a Element,
    fonts: &'a Fonts,
    base: Base,
    labels: &'a [String],
    series: &'a [Series],
    out: String,
}

pub fn draw(element: &Element, fonts: &Fonts) -> String {
    let mut base = Base::of(element);
    if element.size.is_none() {
        base.size = (element.w.min(element.h) * 0.045).clamp(9.0, 28.0);
    }
    if element.color.is_none() {
        base.color = "#374151".to_owned();
    }
    base.line_height = 1.2;
    let mut chart = Chart {
        element,
        fonts,
        base,
        labels: element.labels.as_deref().unwrap_or_default(),
        series: element.series.as_deref().unwrap_or_default(),
        out: String::new(),
    };
    if chart.series.iter().all(|series| series.values.is_empty()) {
        return String::new();
    }
    match element.chart.unwrap_or_default() {
        ChartKind::Pie => chart.slices(0.0),
        ChartKind::Donut => chart.slices(0.6),
        ChartKind::Radar => chart.radar(),
        ChartKind::ProgressBar => chart.progress_bar(),
        ChartKind::ProgressRing => chart.progress_ring(),
        ChartKind::Bar | ChartKind::StackedBar => chart.bars(),
        _ => chart.columns(),
    }
    chart.out
}

fn short(value: f64) -> String {
    let size = value.abs();
    if size >= 1e9 {
        format!("{}B", num((value / 1e8).round() / 10.0))
    } else if size >= 1e6 {
        format!("{}M", num((value / 1e5).round() / 10.0))
    } else if size >= 1e4 {
        format!("{}k", num((value / 1e2).round() / 10.0))
    } else {
        num(value)
    }
}

/// Round numbers from at or below `low` to at or above `high`.
fn ticks(low: f64, high: f64) -> Vec<f64> {
    let high = if high - low > 1e-9 { high } else { low + 1.0 };
    let span = high - low;
    let rough = span / 4.0;
    let power = 10f64.powf(rough.log10().floor());
    let step = [1.0, 2.0, 2.5, 5.0, 10.0]
        .into_iter()
        .map(|factor| factor * power)
        .find(|step| *step >= rough)
        .unwrap_or(rough);
    let from = (low / step).floor() as i64;
    let to = (high / step - 1e-9).ceil().max(from as f64 + 1.0) as i64;
    (from..=to).map(|index| index as f64 * step).collect()
}

impl Chart<'_> {
    fn color(&self, index: usize) -> String {
        if let Some(color) = self.series.get(index).and_then(|series| series.color.clone())
            && !self.is_single_colored_by_label()
        {
            return color;
        }
        self.slice_color(index)
    }

    fn slice_color(&self, index: usize) -> String {
        match self.element.palette.as_deref() {
            Some(palette) if !palette.is_empty() => palette[index % palette.len()].clone(),
            _ => PALETTE[index % PALETTE.len()].to_owned(),
        }
    }

    fn is_single_colored_by_label(&self) -> bool {
        matches!(self.element.chart, Some(ChartKind::Pie | ChartKind::Donut))
    }

    fn width_of(&self, text: &str) -> f64 {
        self.lay(text).width
    }

    fn lay(&self, text: &str) -> crate::text::Layout {
        let run = Run {
            text: text.to_owned(),
            ..Run::default()
        };
        layout(&[run], &self.base, None, self.fonts)
    }

    /// Writes text around a point: `anchor` 0 starts there, 0.5 centers on it and 1 ends there.
    fn label(&mut self, text: &str, x: f64, y: f64, anchor: f64) {
        let text = self.lay(text);
        for part in text.paint(self.fonts, x - text.width * anchor, y - text.height / 2.0) {
            let _ = write!(self.out, r#"<path fill="{}" d="{}"/>"#, part.color, part.d);
        }
    }

    fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, color: &str) {
        let radius = self.element.radius.unwrap_or(0.0).min(w / 2.0).min(h / 2.0).max(0.0);
        let _ = write!(
            self.out,
            r#"<rect x="{}" y="{}" width="{}" height="{}" rx="{}" fill="{color}"/>"#,
            num(x),
            num(y),
            num(w.max(0.0)),
            num(h.max(0.0)),
            num(radius)
        );
    }

    fn line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, opacity: f64) {
        let _ = write!(
            self.out,
            r#"<path d="M{} {}L{} {}" stroke="{GRID}" stroke-opacity="{}" stroke-width="1" fill="none"/>"#,
            num(x1),
            num(y1),
            num(x2),
            num(y2),
            num(opacity)
        );
    }

    /// The names of the series or slices under the chart. Returns the height that is left above.
    fn legend(&mut self, names: Vec<(String, String)>) -> f64 {
        let (w, h) = (self.element.w, self.element.h);
        let names: Vec<_> = names.into_iter().filter(|(name, _)| !name.is_empty()).collect();
        let wanted = self.element.legend.unwrap_or(names.len() > 1);
        if !wanted || names.is_empty() {
            return h;
        }
        let size = self.base.size;
        let widths: Vec<f64> = names.iter().map(|(name, _)| self.width_of(name) + size * 2.4).collect();
        let mut rows: Vec<Vec<usize>> = vec![Vec::new()];
        let mut used = 0.0;
        for (index, width) in widths.iter().enumerate() {
            if used + width > w && !rows[rows.len() - 1].is_empty() {
                rows.push(Vec::new());
                used = 0.0;
            }
            used += width;
            rows.last_mut().expect("starts with one").push(index);
        }
        let row_height = size * 1.7;
        let top = h - rows.len() as f64 * row_height;
        for (row, items) in rows.iter().enumerate() {
            let total: f64 = items.iter().map(|index| widths[*index]).sum();
            let mut x = (w - total + size) / 2.0;
            let y = top + (row as f64 + 0.6) * row_height;
            for index in items {
                let (name, color) = &names[*index];
                let _ = write!(
                    self.out,
                    r#"<circle cx="{}" cy="{}" r="{}" fill="{color}"/>"#,
                    num(x + size * 0.4),
                    num(y),
                    num(size * 0.4)
                );
                self.label(name, x + size * 1.1, y, 0.0);
                x += widths[*index];
            }
        }
        top - size * 0.4
    }

    fn series_legend(&mut self) -> f64 {
        let names = self
            .series
            .iter()
            .enumerate()
            .map(|(index, series)| (series.name.clone(), self.color(index)))
            .collect();
        self.legend(names)
    }

    fn count(&self) -> usize {
        self.series
            .iter()
            .map(|series| series.values.len())
            .chain([self.labels.len()])
            .max()
            .unwrap_or_default()
            .max(1)
    }

    fn is_stacked(&self) -> bool {
        matches!(
            self.element.chart,
            Some(ChartKind::StackedColumn | ChartKind::StackedBar)
        )
    }

    fn ticks(&self) -> Vec<f64> {
        let mut low: f64 = 0.0;
        let mut high: f64 = 0.0;
        for index in 0..self.count() {
            let values = self.series.iter().filter_map(|series| series.values.get(index));
            if self.is_stacked() {
                high = high.max(values.clone().filter(|value| **value > 0.0).sum());
                low = low.min(values.filter(|value| **value < 0.0).sum());
            } else {
                for value in values {
                    high = high.max(*value);
                    low = low.min(*value);
                }
            }
        }
        ticks(low, high)
    }

    fn columns(&mut self) {
        let size = self.base.size;
        let bottom = self.series_legend();
        let ticks = self.ticks();
        let (low, high) = (ticks[0], ticks[ticks.len() - 1]);
        let left = ticks
            .iter()
            .map(|tick| self.width_of(&short(*tick)))
            .fold(0.0, f64::max)
            + size * 0.6;
        let top = size * if self.element.values == Some(true) { 1.6 } else { 0.8 };
        let bottom = bottom - if self.labels.is_empty() { size * 0.6 } else { size * 1.7 };
        let right = self.element.w;
        let y_of = |value: f64| bottom - (value - low) / (high - low) * (bottom - top);
        for tick in &ticks {
            let y = y_of(*tick);
            self.line(left, y, right, y, if *tick == 0.0 { 0.9 } else { 0.3 });
            self.label(&short(*tick), left - size * 0.6, y, 1.0);
        }
        let count = self.count();
        let step = (right - left) / count as f64;
        for (index, label) in self.labels.iter().enumerate() {
            self.label(label, left + step * (index as f64 + 0.5), bottom + size, 0.5);
        }

        let is_line = matches!(self.element.chart, Some(ChartKind::Line | ChartKind::Area));
        let stacked = self.is_stacked();
        let group = step * 0.7;
        let bar = if stacked {
            group
        } else {
            group / self.series.len() as f64
        };
        let mut piles = vec![(0.0, 0.0); count];
        for (at, series) in self.series.iter().enumerate() {
            let color = self.color(at);
            if is_line {
                let points: Vec<(f64, f64)> = series
                    .values
                    .iter()
                    .enumerate()
                    .map(|(index, value)| (left + step * (index as f64 + 0.5), y_of(*value)))
                    .collect();
                let mut d = String::new();
                for (index, (x, y)) in points.iter().enumerate() {
                    let _ = write!(d, "{}{} {}", if index == 0 { 'M' } else { 'L' }, num(*x), num(*y));
                }
                if self.element.chart == Some(ChartKind::Area)
                    && let (Some(first), Some(last)) = (points.first(), points.last())
                {
                    let _ = write!(
                        self.out,
                        r#"<path d="{d}L{} {zero}L{} {zero}Z" fill="{color}" fill-opacity="0.25"/>"#,
                        num(last.0),
                        num(first.0),
                        zero = num(y_of(0.0))
                    );
                }
                let _ = write!(
                    self.out,
                    r#"<path d="{d}" fill="none" stroke="{color}" stroke-width="{}" stroke-linejoin="round" stroke-linecap="round"/>"#,
                    num(size * 0.22)
                );
                for (index, (x, y)) in points.iter().enumerate() {
                    let _ = write!(
                        self.out,
                        r#"<circle cx="{}" cy="{}" r="{}" fill="{color}"/>"#,
                        num(*x),
                        num(*y),
                        num(size * 0.28)
                    );
                    if self.element.values == Some(true) {
                        self.label(&short(series.values[index]), *x, y - size * 0.95, 0.5);
                    }
                }
                continue;
            }
            for (index, value) in series.values.iter().enumerate() {
                let start = left + step * index as f64 + (step - group) / 2.0;
                let (x, from) = if stacked {
                    let pile = &mut piles[index];
                    let from = if *value >= 0.0 { &mut pile.0 } else { &mut pile.1 };
                    let before = *from;
                    *from += value;
                    (start, before)
                } else {
                    (start + bar * at as f64, 0.0)
                };
                let (a, b) = (y_of(from), y_of(from + value));
                self.rect(x + bar * 0.05, a.min(b), bar * 0.9, (a - b).abs(), &color);
                if self.element.values == Some(true) && !stacked {
                    self.label(&short(*value), x + bar / 2.0, a.min(b) - size * 0.7, 0.5);
                }
            }
        }
    }

    fn bars(&mut self) {
        let size = self.base.size;
        let bottom = self.series_legend() - size * 1.6;
        let ticks = self.ticks();
        let (low, high) = (ticks[0], ticks[ticks.len() - 1]);
        let left = self
            .labels
            .iter()
            .map(|label| self.width_of(label))
            .fold(0.0, f64::max)
            .min(self.element.w * 0.45)
            + size * 0.8;
        let right = self.element.w - size * if self.element.values == Some(true) { 2.6 } else { 1.0 };
        let x_of = |value: f64| left + (value - low) / (high - low) * (right - left);
        for tick in &ticks {
            let x = x_of(*tick);
            self.line(x, 0.0, x, bottom, if *tick == 0.0 { 0.9 } else { 0.3 });
            self.label(&short(*tick), x, bottom + size, 0.5);
        }
        let count = self.count();
        let step = bottom / count as f64;
        for (index, label) in self.labels.iter().enumerate() {
            self.label(label, left - size * 0.6, step * (index as f64 + 0.5), 1.0);
        }
        let stacked = self.is_stacked();
        let group = step * 0.7;
        let bar = if stacked {
            group
        } else {
            group / self.series.len() as f64
        };
        let mut piles = vec![0.0; count];
        for (at, series) in self.series.iter().enumerate() {
            let color = self.color(at);
            for (index, value) in series.values.iter().enumerate() {
                let start = step * index as f64 + (step - group) / 2.0;
                let (y, from) = if stacked {
                    let before = piles[index];
                    piles[index] += value;
                    (start, before)
                } else {
                    (start + bar * at as f64, 0.0)
                };
                let (a, b) = (x_of(from), x_of(from + value));
                self.rect(a.min(b), y + bar * 0.05, (a - b).abs(), bar * 0.9, &color);
                if self.element.values == Some(true) && !stacked {
                    self.label(&short(*value), a.max(b) + size * 0.4, y + bar / 2.0, 0.0);
                }
            }
        }
    }

    fn slices(&mut self, hole: f64) {
        let values: Vec<f64> = self.series[0].values.iter().map(|value| value.max(0.0)).collect();
        let total: f64 = values.iter().sum();
        if total <= 0.0 {
            return;
        }
        let names = (0..values.len())
            .map(|index| {
                (
                    self.labels.get(index).cloned().unwrap_or_default(),
                    self.slice_color(index),
                )
            })
            .collect();
        let bottom = self.legend(names);
        let (cx, cy) = (self.element.w / 2.0, bottom / 2.0);
        let radius = cx.min(cy);
        let inner = radius * hole;
        let mut from = 0.0;
        for (index, value) in values.iter().enumerate().filter(|(_, value)| **value > 0.0) {
            let to = from + value / total;
            let color = self.slice_color(index);
            let d = ring_part(cx, cy, radius, inner, from, to);
            let _ = write!(self.out, r#"<path d="{d}" fill="{color}" fill-rule="evenodd"/>"#);
            if self.element.values.unwrap_or(true) && to - from > 0.04 {
                let angle = (from + to) * PI - PI / 2.0;
                let distance = if hole > 0.0 {
                    (radius + inner) / 2.0
                } else {
                    radius * 0.66
                };
                let shown = std::mem::replace(&mut self.base.color, readable_on(&color).to_owned());
                self.label(
                    &format!("{}%", num((value / total * 100.0).round())),
                    cx + angle.cos() * distance,
                    cy + angle.sin() * distance,
                    0.5,
                );
                self.base.color = shown;
            }
            from = to;
        }
    }

    fn radar(&mut self) {
        let size = self.base.size;
        let bottom = self.series_legend();
        let count = self.count().max(3);
        let high = *self.ticks().last().expect("has ticks");
        let (cx, cy) = (self.element.w / 2.0, bottom / 2.0);
        let radius = (cx.min(cy) - size * 1.8).max(1.0);
        let at = |index: usize, share: f64| {
            let angle = index as f64 / count as f64 * 2.0 * PI - PI / 2.0;
            (cx + angle.cos() * radius * share, cy + angle.sin() * radius * share)
        };
        let web = |shares: Vec<f64>| {
            let mut d = String::new();
            for (index, share) in shares.into_iter().enumerate() {
                let (x, y) = at(index, share);
                let _ = write!(d, "{}{} {}", if index == 0 { 'M' } else { 'L' }, num(x), num(y));
            }
            d + "Z"
        };
        for ring in 1..=4 {
            let d = web(vec![f64::from(ring) / 4.0; count]);
            let _ = write!(
                self.out,
                r#"<path d="{d}" fill="none" stroke="{GRID}" stroke-opacity="0.4"/>"#
            );
        }
        for index in 0..count {
            let (x, y) = at(index, 1.0);
            self.line(cx, cy, x, y, 0.4);
        }
        for (index, label) in self.labels.iter().enumerate() {
            let (x, y) = at(index, 1.0 + size * 1.1 / radius);
            let anchor = if (x - cx).abs() < 1.0 {
                0.5
            } else if x > cx {
                0.0
            } else {
                1.0
            };
            self.label(label, x, y, anchor);
        }
        for (index, series) in self.series.iter().enumerate() {
            let color = self.color(index);
            let shares = (0..count)
                .map(|at| (series.values.get(at).copied().unwrap_or_default() / high).clamp(0.0, 1.0))
                .collect();
            let d = web(shares);
            let _ = write!(
                self.out,
                r#"<path d="{d}" fill="{color}" fill-opacity="0.2" stroke="{color}" stroke-width="{}" stroke-linejoin="round"/>"#,
                num(size * 0.2)
            );
        }
    }

    /// The first value out of the second one, or out of 100.
    fn share(&self) -> f64 {
        let values = &self.series[0].values;
        let of = values.get(1).copied().filter(|of| *of > 0.0).unwrap_or(100.0);
        (values.first().copied().unwrap_or_default() / of).clamp(0.0, 1.0)
    }

    fn progress_bar(&mut self) {
        let (w, h) = (self.element.w, self.element.h);
        let color = self.color(0);
        let radius = self.element.radius.unwrap_or(h / 2.0).min(h / 2.0);
        for (width, opacity) in [(w, 0.2), (w * self.share(), 1.0)] {
            let _ = write!(
                self.out,
                r#"<rect width="{}" height="{}" rx="{}" fill="{color}" fill-opacity="{}"/>"#,
                num(width),
                num(h),
                num(radius.min(width / 2.0)),
                num(opacity)
            );
        }
        if self.element.values == Some(true) {
            let share = self.share();
            self.base.size = self.element.size.unwrap_or(h * 0.5);
            let text = format!("{}%", num((share * 100.0).round()));
            if share > 0.2 {
                self.base.color = readable_on(&color).to_owned();
            }
            let x = if share > 0.2 {
                w * share - h * 0.4
            } else {
                w * share + h * 0.3
            };
            self.label(&text, x, h / 2.0, if share > 0.2 { 1.0 } else { 0.0 });
        }
    }

    fn progress_ring(&mut self) {
        let (cx, cy) = (self.element.w / 2.0, self.element.h / 2.0);
        let radius = cx.min(cy);
        let color = self.color(0);
        let share = self.share();
        for (to, opacity) in [(1.0, 0.2), (share, 1.0)] {
            if to > 0.0 {
                let d = ring_part(cx, cy, radius, radius * 0.78, 0.0, to);
                let _ = write!(
                    self.out,
                    r#"<path d="{d}" fill="{color}" fill-opacity="{}" fill-rule="evenodd"/>"#,
                    num(opacity)
                );
            }
        }
        if self.element.values.unwrap_or(true) {
            self.base.size = self.element.size.unwrap_or(radius * 0.45);
            self.base.weight = self.element.weight.unwrap_or(700);
            self.label(&format!("{}%", num((share * 100.0).round())), cx, cy, 0.5);
        }
    }
}

/// A slice from one share of the circle to another, starting at the top.
fn ring_part(cx: f64, cy: f64, radius: f64, inner: f64, from: f64, to: f64) -> String {
    if to - from > 0.9999 {
        let mut d = crate::shapes::ellipse(cx, cy, radius, radius);
        if inner > 0.0 {
            d += &crate::shapes::ellipse(cx, cy, inner, inner);
        }
        return d;
    }
    let at = |share: f64, distance: f64| {
        let angle = share * 2.0 * PI - PI / 2.0;
        format!(
            "{} {}",
            num(cx + angle.cos() * distance),
            num(cy + angle.sin() * distance)
        )
    };
    let large = u8::from(to - from > 0.5);
    let r = num(radius);
    if inner <= 0.0 {
        return format!(
            "M{} {}L{}A{r} {r} 0 {large} 1 {}Z",
            num(cx),
            num(cy),
            at(from, radius),
            at(to, radius)
        );
    }
    let i = num(inner);
    format!(
        "M{}A{r} {r} 0 {large} 1 {}L{}A{i} {i} 0 {large} 0 {}Z",
        at(from, radius),
        at(to, radius),
        at(to, inner),
        at(from, inner)
    )
}

/// White or near black, whichever is easier to read on `color`.
pub fn readable_on(color: &str) -> &'static str {
    let white = crate::check::contrast("#ffffff", color);
    if white >= 2.6 { "#ffffff" } else { "#111827" }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn axes_use_round_numbers() {
        assert_eq!(ticks(0.0, 87.0), [0.0, 25.0, 50.0, 75.0, 100.0]);
        assert_eq!(ticks(0.0, 100.0), [0.0, 25.0, 50.0, 75.0, 100.0]);
        assert_eq!(ticks(-3.0, 4.0), [-4.0, -2.0, 0.0, 2.0, 4.0]);
        assert_eq!(ticks(0.0, 0.0).len(), 5);
        assert_eq!(short(1_250_000.0), "1.3M");
        assert_eq!(short(950.0), "950");
    }
}
