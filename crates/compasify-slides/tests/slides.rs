use std::sync::Arc;

use compasify_design::export::Assets;
use compasify_design::{Context, Document, Fonts, Kind, apply, parse};
use compasify_slides::{read, write};
use serde_json::{Value, json};

fn fonts() -> Fonts {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../public/fonts/design");
    let list: Value = serde_json::from_slice(&std::fs::read(format!("{folder}/fonts.json")).unwrap()).unwrap();
    let mut fonts = Fonts::default();
    for family in list.as_array().unwrap() {
        for file in family["files"].as_array().unwrap() {
            fonts
                .add(
                    family["family"].as_str().unwrap(),
                    file["weight"].as_u64().unwrap() as u16,
                    file["italic"].as_bool().unwrap(),
                    std::fs::read(format!("{folder}/{}", file["file"].as_str().unwrap())).unwrap(),
                )
                .unwrap();
        }
    }
    fonts
}

fn draw(fonts: &Fonts, ops: Value) -> Document {
    let start = Document {
        width: 1280.0,
        height: 720.0,
        ..Document::default()
    };
    let mut count = 0;
    let mut new_id = || {
        count += 1;
        format!("n{count}")
    };
    apply(
        &start,
        parse(ops).unwrap(),
        &mut Context {
            fonts,
            new_id: &mut new_id,
            strict: true,
        },
    )
    .unwrap()
}

/// What was read is a design the engine accepts as it is.
fn accept(fonts: &Fonts, document: Document) -> Document {
    let mut count = 0;
    let mut new_id = || {
        count += 1;
        format!("i{count}")
    };
    let pages: Vec<Value> = document
        .pages
        .iter()
        .map(|page| json!({ "op": "add_page", "page": page }))
        .collect();
    let mut done = apply(
        &Document {
            width: document.width,
            height: document.height,
            ..Document::default()
        },
        parse(json!(pages)).unwrap(),
        &mut Context {
            fonts,
            new_id: &mut new_id,
            strict: true,
        },
    )
    .unwrap();
    done.pages.remove(0);
    done
}

fn pixel() -> Vec<u8> {
    let page = Document {
        width: 40.0,
        height: 20.0,
        ..Document::default()
    };
    compasify_design::export::png(&page, &page.pages[0], &Fonts::default(), &Assets::new(), 1.0, false).unwrap()
}

fn sample(fonts: &Fonts) -> (Document, Assets) {
    let document = draw(
        fonts,
        json!([
            { "op": "update_page", "page": "p1", "set": { "name": "Mở đầu", "notes": "Chào mọi người\nGiới thiệu", "background": "#f8fafc" } },
            { "op": "add", "page": "p1", "elements": [
                { "type": "text", "x": 80, "y": 60, "w": 900, "font": "Inter", "size": 48, "weight": 700, "color": "#1d4ed8",
                  "runs": [{ "text": "Kế hoạch " }, { "text": "quý 3", "color": "#dc2626", "italic": true }] },
                { "type": "text", "x": 80, "y": 160, "w": 500, "size": 24, "list": "bullet", "text": "Việc thứ nhất\n\tViệc nhỏ hơn\nViệc thứ hai & <ba>" },
                { "type": "shape", "shape": "rect", "x": 700, "y": 160, "w": 240, "h": 120, "radius": 16, "fill": "#0ea5e980",
                  "stroke": { "color": "#0f172a", "width": 3, "dash": "dashed" }, "text": "Bên trong", "rotation": 15, "link": "https://example.com/?a=1&b=2",
                  "shadow": { "x": 4, "y": 4, "blur": 12, "color": "#00000055" } },
                { "type": "shape", "shape": "star", "x": 1000, "y": 160, "w": 120, "h": 120,
                  "fill": { "gradient": "linear", "angle": 90, "stops": [{ "color": "#f59e0b", "at": 0 }, { "color": "#ef4444", "at": 1 }] } },
                { "type": "line", "from": [100, 400], "to": [400, 500], "end": "arrow", "stroke": { "color": "#111827", "width": 4 } },
                { "type": "line", "route": "elbow", "from": [450, 500], "to": [600, 400], "end": "triangle" },
                { "type": "image", "x": 700, "y": 400, "w": 200, "h": 200, "src": "asset:7", "ratio": 2, "shape": "ellipse" },
                { "type": "qr", "x": 1000, "y": 400, "w": 160, "h": 160, "value": "https://example.com" }
            ] },
            { "op": "add_page", "page": { "id": "p2", "elements": [
                { "type": "table", "x": 60, "y": 60, "w": 560, "header": true, "stripe": "#f3f4f6", "stroke": { "color": "#d1d5db", "width": 1 },
                  "size": 18, "rows": [["Việc", "Điểm"], ["A", "3"], ["B", "5"]] },
                { "type": "chart", "x": 660, "y": 60, "w": 560, "h": 360, "chart": "column", "labels": ["T1", "T2"],
                  "series": [{ "name": "Đã xong", "values": [3, 5.5] }, { "name": "Còn lại", "values": [4, 2] }] },
                { "type": "chart", "x": 60, "y": 400, "w": 400, "h": 300, "chart": "donut", "labels": ["A", "B"], "series": [{ "values": [1, 3] }] },
                { "type": "path", "x": 700, "y": 500, "w": 200, "h": 100, "view": [100, 50], "d": "M0 25Q25 0 50 25T100 25", "stroke": { "color": "#16a34a", "width": 5 } },
                { "type": "text", "x": 950, "y": 500, "w": 260, "size": 40, "text": "Nổi bật", "effect": { "type": "neon", "color": "#a21caf" } }
            ] } }
        ]),
    );
    (document, Assets::from([("7".to_owned(), Arc::new(pixel()))]))
}

#[test]
fn a_written_presentation_reads_back() {
    let fonts = fonts();
    let (document, assets) = sample(&fonts);
    let bytes = write(&document, &fonts, &assets).unwrap();
    if let Ok(path) = std::env::var("SLIDES_SAMPLE") {
        std::fs::write(path, &bytes).unwrap();
    }

    let deck = read(&bytes, &fonts).unwrap();
    assert!(deck.lost.is_empty(), "{:?}", deck.lost);
    let read = accept(&fonts, deck.document);
    assert_eq!((read.width, read.height), (1280.0, 720.0));
    assert_eq!(read.pages.len(), 2);
    assert_eq!(read.pages[0].name, "Mở đầu");
    assert_eq!(read.pages[0].notes, "Chào mọi người\nGiới thiệu");

    let first = &read.pages[0].elements;
    let title = &first[0];
    assert_eq!(title.plain_text(), "Kế hoạch quý 3");
    assert_eq!(
        (title.size, title.weight, title.font.as_deref()),
        (Some(48.0), Some(700), Some("Inter"))
    );
    assert!(
        (title.x - 80.0).abs() < 0.1 && (title.y - 60.0).abs() < 1.0,
        "{} {}",
        title.x,
        title.y
    );
    assert_eq!(title.runs.as_ref().unwrap()[1].color.as_deref(), Some("#dc2626"));
    assert_eq!(
        first[1].plain_text(),
        "Việc thứ nhất\n\tViệc nhỏ hơn\nViệc thứ hai & <ba>"
    );
    let shape = &first[2];
    assert_eq!((shape.kind, shape.shape.as_deref()), (Kind::Shape, Some("rect")));
    assert_eq!((shape.rotation, shape.plain_text().as_str()), (15.0, "Bên trong"));
    assert!((shape.radius.unwrap() - 16.0).abs() < 0.1);
    assert_eq!(shape.link.as_deref(), Some("https://example.com/?a=1&b=2"));
    assert_eq!(first[3].kind, Kind::Path);
    let line = &first[4];
    let original = &document.pages[0].elements[4];
    assert!((line.w - original.w).abs() < 0.1 && (line.rotation - original.rotation).abs() < 0.1);
    let photo = &first[6];
    assert_eq!((photo.kind, photo.shape.as_deref()), (Kind::Image, Some("ellipse")));
    assert_eq!(first[7].kind, Kind::Image, "a QR code becomes a picture");
    assert_eq!(deck.pictures.len(), 3);

    let second = &read.pages[1].elements;
    assert_eq!(second[0].plain_text(), "Việc Điểm\nA 3\nB 5");
    assert_eq!(second[1].series.as_ref().unwrap()[0].values, [3.0, 5.5]);
    assert_eq!(second[1].labels.as_deref().unwrap(), ["T1", "T2"]);
    assert_eq!(second[2].series.as_ref().unwrap()[0].values, [1.0, 3.0]);
}

#[test]
fn other_files_are_refused() {
    let fonts = Fonts::default();
    assert!(read(b"not a zip", &fonts).is_err());
    assert!(read(&[], &fonts).is_err());
}

/// Reads any file given by hand and draws its first slides, to compare them with PowerPoint.
#[test]
#[ignore = "needs SLIDES_FILE and SLIDES_OUT"]
fn draws_a_file() {
    let fonts = fonts();
    let bytes = std::fs::read(std::env::var("SLIDES_FILE").unwrap()).unwrap();
    let out = std::env::var("SLIDES_OUT").unwrap();
    let deck = read(&bytes, &fonts).unwrap();
    println!("lost: {:?}", deck.lost);
    let assets: Assets = deck
        .pictures
        .into_iter()
        .enumerate()
        .map(|(index, picture)| ((index + 1).to_string(), Arc::new(picture.bytes)))
        .collect();
    let document = accept(&fonts, deck.document);
    for (index, page) in document.pages.iter().take(12).enumerate() {
        let png = compasify_design::export::png(&document, page, &fonts, &assets, 0.6, false).unwrap();
        std::fs::write(format!("{out}/{}.png", index + 1), png).unwrap();
    }
    std::fs::write(format!("{out}/again.pptx"), write(&document, &fonts, &assets).unwrap()).unwrap();
}
