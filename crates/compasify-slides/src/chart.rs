//! Charts: Office keeps the numbers of a chart twice, in the chart and in a small workbook next to it.

use std::fmt::Write as _;
use std::io::{Cursor, Write as _};

use compasify_design::{CHART_COLORS, ChartKind, Element, Fill, Kind, Series};

use crate::color::{Colors, Paint, paint_in};
use crate::text;
use crate::xml::{Node, escape};

pub struct Found {
    pub element: Element,
    pub title: String,
    /// Nothing of the chart had to be left out.
    pub is_whole: bool,
}

/// The cached texts or numbers of a reference, in order.
fn points(node: Option<&Node>) -> Vec<String> {
    let Some(node) = node else { return Vec::new() };
    let Some(list) = ["strCache", "numCache", "strLit", "numLit", "multiLvlStrCache"]
        .iter()
        .find_map(|name| {
            if node.name == *name {
                Some(node)
            } else {
                node.find(name)
            }
        })
    else {
        return Vec::new();
    };
    // Categories with several levels keep the closest one first.
    let list = list.child("lvl").unwrap_or(list);
    let count = list
        .child("ptCount")
        .and_then(|count| count.num("val"))
        .unwrap_or_default() as usize;
    let mut found = vec![String::new(); count.min(1_000)];
    for point in list.all("pt") {
        let at = point.num("idx").unwrap_or_default() as usize;
        if let (Some(slot), Some(value)) = (found.get_mut(at), point.child("v")) {
            slot.clone_from(&value.text);
        }
    }
    found
}

pub fn read(root: &Node, colors: &Colors<'_>) -> Option<Found> {
    let chart = root.child("chart")?;
    let plot = chart.child("plotArea")?;
    let parts: Vec<&Node> = plot
        .children
        .iter()
        .filter(|part| part.name.ends_with("Chart"))
        .collect();
    let kind_of = |part: &Node| {
        let word = |name: &str| part.child(name).and_then(|node| node.attr("val")).unwrap_or_default();
        let is_stacked = word("grouping").to_ascii_lowercase().contains("stacked");
        Some(match (part.name.as_str(), word("barDir") == "bar") {
            ("barChart" | "bar3DChart", true) if is_stacked => ChartKind::StackedBar,
            ("barChart" | "bar3DChart", true) => ChartKind::Bar,
            ("barChart" | "bar3DChart", false) if is_stacked => ChartKind::StackedColumn,
            ("barChart" | "bar3DChart", false) => ChartKind::Column,
            ("lineChart" | "line3DChart", _) => ChartKind::Line,
            ("areaChart" | "area3DChart", _) => ChartKind::Area,
            ("pieChart" | "pie3DChart" | "ofPieChart", _) => ChartKind::Pie,
            ("doughnutChart", _) => ChartKind::Donut,
            ("radarChart", _) => ChartKind::Radar,
            _ => return None,
        })
    };
    let (part, kind) = parts.iter().find_map(|part| Some((*part, kind_of(part)?)))?;
    let accents = colors.theme.map(crate::color::Theme::accents).unwrap_or_default();
    let mut labels = Vec::new();
    let mut series = Vec::new();
    for item in part.all("ser").take(50) {
        if labels.is_empty() {
            labels = points(item.child("cat"));
        }
        let values: Vec<f64> = points(item.child("val"))
            .iter()
            .map(|value| value.parse().unwrap_or(0.0))
            .collect();
        let line = item.at(&["spPr", "ln"]);
        let look = item.child("spPr");
        let color = if kind == ChartKind::Line { line.or(look) } else { look }
            .and_then(|look| paint_in(look, colors))
            .and_then(|paint| match paint {
                Paint::Fill(Fill::Color(color)) => Some(color),
                Paint::Fill(Fill::Gradient(gradient)) => gradient.stops.first().map(|stop| stop.color.clone()),
                _ => None,
            });
        series.push(Series {
            name: points(item.child("tx")).join(" ").chars().take(200).collect(),
            values,
            color,
        });
    }
    if series.iter().all(|series| series.values.is_empty()) {
        return None;
    }
    let count = series
        .iter()
        .map(|series| series.values.len())
        .max()
        .unwrap_or_default();
    if labels.is_empty() {
        labels = (1..=count).map(|number| number.to_string()).collect();
    }
    let labels = labels
        .into_iter()
        .map(|label| label.chars().take(200).collect())
        .collect();
    // Slices have colors of their own.
    let mut palette = accents;
    if matches!(kind, ChartKind::Pie | ChartKind::Donut)
        && let Some(first) = part.child("ser")
    {
        for slice in first.all("dPt") {
            let at = slice
                .child("idx")
                .and_then(|index| index.num("val"))
                .unwrap_or_default() as usize;
            if let Some(Paint::Fill(Fill::Color(color))) = slice.child("spPr").and_then(|look| paint_in(look, colors))
                && at < 1_000
            {
                while palette.len() <= at {
                    palette.push(CHART_COLORS[palette.len() % CHART_COLORS.len()].to_owned());
                }
                palette[at] = color;
            }
        }
    }
    Some(Found {
        element: Element {
            kind: Kind::Chart,
            chart: Some(kind),
            labels: Some(labels),
            series: Some(series),
            palette: (!palette.is_empty()).then_some(palette),
            legend: Some(chart.child("legend").is_some()),
            values: Some(
                part.find("dLbls")
                    .and_then(|labels| labels.child("showVal"))
                    .and_then(|shown| shown.flag("val"))
                    == Some(true),
            ),
            font: Some("Roboto".to_owned()),
            ..Element::default()
        },
        title: chart
            .at(&["title", "tx", "rich"])
            .map(text::plain)
            .unwrap_or_default()
            .replace('\n', " "),
        is_whole: parts.len() == 1,
    })
}

fn solid(color: &str) -> String {
    crate::write::solid(color)
}

fn column_name(index: usize) -> String {
    let mut letters = Vec::new();
    let mut left = index + 1;
    while left > 0 {
        letters.push(char::from(b'A' + ((left - 1) % 26) as u8));
        left = (left - 1) / 26;
    }
    letters.iter().rev().collect()
}

/// Whether Office has a chart of this kind.
pub fn can_write(element: &Element) -> bool {
    !matches!(
        element.chart.unwrap_or_default(),
        ChartKind::ProgressBar | ChartKind::ProgressRing
    ) && element.series.iter().flatten().any(|series| !series.values.is_empty())
}

struct Data<'a> {
    labels: Vec<String>,
    series: &'a [Series],
}

impl<'a> Data<'a> {
    fn of(element: &'a Element) -> Self {
        let series = element.series.as_deref().unwrap_or_default();
        let count = series
            .iter()
            .map(|series| series.values.len())
            .max()
            .unwrap_or_default();
        let known = element.labels.as_deref().unwrap_or_default();
        Self {
            labels: (0..count.max(known.len()))
                .map(|index| known.get(index).cloned().unwrap_or_else(|| (index + 1).to_string()))
                .collect(),
            series,
        }
    }
}

/// The chart part. Its data is in the workbook the link `rId1` points at.
pub fn write(element: &Element) -> String {
    let kind = element.chart.unwrap_or_default();
    let data = Data::of(element);
    let last = data.labels.len() + 1;
    let color_at = |index: usize| -> String {
        match element.palette.as_deref() {
            Some(palette) if !palette.is_empty() => palette[index % palette.len()].clone(),
            _ => CHART_COLORS[index % CHART_COLORS.len()].to_owned(),
        }
    };
    let is_round = matches!(kind, ChartKind::Pie | ChartKind::Donut);
    let size = element
        .size
        .unwrap_or_else(|| (element.w.min(element.h) * 0.045).clamp(9.0, 28.0));
    let color = element.color.as_deref().unwrap_or("#374151");
    let font = escape(element.font.as_deref().unwrap_or(compasify_design::DEFAULT_FONT));
    let texts = format!(
        r#"<c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz="{}">{}<a:latin typeface="{font}"/></a:defRPr></a:pPr><a:endParaRPr lang="en-US"/></a:p></c:txPr>"#,
        (size * 75.0).round().max(100.0),
        solid(color)
    );
    let labels = format!(
        r#"<c:dLbls><c:showLegendKey val="0"/><c:showVal val="{}"/><c:showCatName val="0"/><c:showSerName val="0"/><c:showPercent val="0"/><c:showBubbleSize val="0"/></c:dLbls>"#,
        u8::from(element.values == Some(true))
    );

    let mut series = String::new();
    for (index, item) in data.series.iter().enumerate() {
        let column = column_name(index + 1);
        let color = item.color.clone().unwrap_or_else(|| color_at(index));
        let _ = write!(
            series,
            r#"<c:ser><c:idx val="{index}"/><c:order val="{index}"/><c:tx><c:strRef><c:f>Sheet1!${column}$1</c:f><c:strCache><c:ptCount val="1"/><c:pt idx="0"><c:v>{}</c:v></c:pt></c:strCache></c:strRef></c:tx>"#,
            escape(&item.name)
        );
        series += &match kind {
            ChartKind::Line | ChartKind::Radar => format!(
                r#"<c:spPr><a:ln w="28575" cap="rnd">{}<a:round/></a:ln></c:spPr><c:marker><c:symbol val="circle"/><c:size val="5"/><c:spPr>{}</c:spPr></c:marker>"#,
                solid(&color),
                solid(&color)
            ),
            _ if is_round => String::new(),
            _ => format!("<c:spPr>{}</c:spPr>", solid(&color)),
        };
        if matches!(
            kind,
            ChartKind::Column | ChartKind::Bar | ChartKind::StackedColumn | ChartKind::StackedBar
        ) {
            series += r#"<c:invertIfNegative val="0"/>"#;
        }
        if is_round {
            for slice in 0..item.values.len() {
                let _ = write!(
                    series,
                    r#"<c:dPt><c:idx val="{slice}"/><c:bubble3D val="0"/><c:spPr>{}</c:spPr></c:dPt>"#,
                    solid(&color_at(slice))
                );
            }
        }
        let _ = write!(
            series,
            r#"<c:cat><c:strRef><c:f>Sheet1!$A$2:$A${last}</c:f><c:strCache><c:ptCount val="{}"/>"#,
            data.labels.len()
        );
        for (at, label) in data.labels.iter().enumerate() {
            let _ = write!(series, r#"<c:pt idx="{at}"><c:v>{}</c:v></c:pt>"#, escape(label));
        }
        let _ = write!(
            series,
            r#"</c:strCache></c:strRef></c:cat><c:val><c:numRef><c:f>Sheet1!${column}$2:${column}${last}</c:f><c:numCache><c:formatCode>General</c:formatCode><c:ptCount val="{}"/>"#,
            data.labels.len()
        );
        for (at, value) in item.values.iter().enumerate() {
            let _ = write!(series, r#"<c:pt idx="{at}"><c:v>{value}</c:v></c:pt>"#);
        }
        series += "</c:numCache></c:numRef></c:val>";
        if kind == ChartKind::Line {
            series += r#"<c:smooth val="0"/>"#;
        }
        series += "</c:ser>";
    }

    let axes = r#"<c:axId val="111"/><c:axId val="222"/>"#;
    let bars = |direction: &str, is_stacked: bool| {
        format!(
            r#"<c:barChart><c:barDir val="{direction}"/><c:grouping val="{}"/><c:varyColors val="0"/>{series}{labels}<c:gapWidth val="60"/>{}{axes}</c:barChart>"#,
            if is_stacked { "stacked" } else { "clustered" },
            if is_stacked { r#"<c:overlap val="100"/>"# } else { "" }
        )
    };
    let plot = match kind {
        ChartKind::Bar => bars("bar", false),
        ChartKind::StackedBar => bars("bar", true),
        ChartKind::StackedColumn => bars("col", true),
        ChartKind::Line => format!(
            r#"<c:lineChart><c:grouping val="standard"/><c:varyColors val="0"/>{series}{labels}<c:marker val="1"/>{axes}</c:lineChart>"#
        ),
        ChartKind::Area => format!(
            r#"<c:areaChart><c:grouping val="standard"/><c:varyColors val="0"/>{series}{labels}{axes}</c:areaChart>"#
        ),
        ChartKind::Radar => format!(
            r#"<c:radarChart><c:radarStyle val="marker"/><c:varyColors val="0"/>{series}{labels}{axes}</c:radarChart>"#
        ),
        ChartKind::Pie => {
            format!(r#"<c:pieChart><c:varyColors val="1"/>{series}{labels}<c:firstSliceAng val="0"/></c:pieChart>"#)
        }
        ChartKind::Donut => format!(
            r#"<c:doughnutChart><c:varyColors val="1"/>{series}{labels}<c:firstSliceAng val="0"/><c:holeSize val="60"/></c:doughnutChart>"#
        ),
        _ => bars("col", false),
    };
    let axes = if is_round {
        String::new()
    } else {
        let is_lying = matches!(kind, ChartKind::Bar | ChartKind::StackedBar);
        let (names, numbers) = if is_lying { ("l", "b") } else { ("b", "l") };
        // Office counts the rows of a lying chart from the bottom.
        let order = if is_lying { "maxMin" } else { "minMax" };
        let line = format!(r#"<c:spPr><a:ln w="9525">{}</a:ln></c:spPr>"#, solid("#d1d5db"));
        format!(
            r#"<c:catAx><c:axId val="111"/><c:scaling><c:orientation val="{order}"/></c:scaling><c:delete val="0"/><c:axPos val="{names}"/><c:numFmt formatCode="General" sourceLinked="0"/><c:majorTickMark val="none"/><c:minorTickMark val="none"/><c:tickLblPos val="low"/>{line}<c:crossAx val="222"/><c:crosses val="autoZero"/></c:catAx><c:valAx><c:axId val="222"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="{numbers}"/><c:majorGridlines>{line}</c:majorGridlines><c:numFmt formatCode="General" sourceLinked="0"/><c:majorTickMark val="none"/><c:minorTickMark val="none"/><c:tickLblPos val="nextTo"/><c:spPr><a:ln><a:noFill/></a:ln></c:spPr><c:crossAx val="111"/><c:crosses val="{}"/></c:valAx>"#,
            if is_lying { "max" } else { "autoZero" }
        )
    };
    let names = if is_round {
        data.labels.len()
    } else {
        data.series.iter().filter(|item| !item.name.is_empty()).count()
    };
    let legend = if element.legend.unwrap_or(names > 1) {
        r#"<c:legend><c:legendPos val="b"/><c:overlay val="0"/></c:legend>"#
    } else {
        ""
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><c:roundedCorners val="0"/><c:chart><c:autoTitleDeleted val="1"/><c:plotArea><c:layout/>{plot}{axes}</c:plotArea>{legend}<c:plotVisOnly val="1"/><c:dispBlanksAs val="gap"/></c:chart><c:spPr><a:noFill/><a:ln><a:noFill/></a:ln></c:spPr>{texts}<c:externalData r:id="rId1"><c:autoUpdate val="0"/></c:externalData></c:chartSpace>"#
    )
}

/// The numbers as an Excel file, which opens when someone edits the data of the chart.
pub fn workbook(element: &Element) -> Result<Vec<u8>, String> {
    let data = Data::of(element);
    let text = |place: String, text: &str| {
        format!(
            r#"<c r="{place}" t="inlineStr"><is><t xml:space="preserve">{}</t></is></c>"#,
            escape(text)
        )
    };
    let mut rows = String::from(r#"<row r="1">"#);
    rows += &text("A1".to_owned(), " ");
    for (index, series) in data.series.iter().enumerate() {
        rows += &text(format!("{}1", column_name(index + 1)), &series.name);
    }
    rows += "</row>";
    for (index, label) in data.labels.iter().enumerate() {
        let row = index + 2;
        let _ = write!(rows, r#"<row r="{row}">{}"#, text(format!("A{row}"), label));
        for (column, series) in data.series.iter().enumerate() {
            if let Some(value) = series.values.get(index) {
                let _ = write!(rows, r#"<c r="{}{row}"><v>{value}</v></c>"#, column_name(column + 1));
            }
        }
        rows += "</row>";
    }
    let sheet = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>{rows}</sheetData></worksheet>"#
    );
    let parts = [
        (
            "[Content_Types].xml",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>"#,
        ),
        (
            "_rels/.rels",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#,
        ),
        (
            "xl/workbook.xml",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
        ),
        (
            "xl/_rels/workbook.xml.rels",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#,
        ),
        ("xl/worksheets/sheet1.xml", sheet.as_str()),
    ];
    let failed = |error: &dyn std::fmt::Display| format!("The data of a chart could not be written: {error}");
    let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in parts {
        archive
            .start_file(name, zip::write::SimpleFileOptions::default())
            .map_err(|error| failed(&error))?;
        archive.write_all(content.as_bytes()).map_err(|error| failed(&error))?;
    }
    Ok(archive.finish().map_err(|error| failed(&error))?.into_inner())
}
