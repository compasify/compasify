use std::sync::Arc;

use compasify_design::{Context, Document, Element, Fonts, Kind, Op, apply, check, diff, parse};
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

struct Desk {
    fonts: Fonts,
    count: usize,
    document: Document,
}

impl Desk {
    fn new() -> Self {
        Self {
            fonts: fonts(),
            count: 0,
            document: Document::default(),
        }
    }

    fn run(&mut self, ops: Vec<Op>, strict: bool) -> Result<(), String> {
        let count = &mut self.count;
        self.document = apply(
            &self.document,
            ops,
            &mut Context {
                fonts: &self.fonts,
                new_id: &mut || {
                    *count += 1;
                    format!("n{count}")
                },
                strict,
            },
        )?;
        Ok(())
    }

    fn ops(&mut self, ops: Value) -> Result<(), String> {
        self.run(parse(ops)?, true)
    }

    fn get(&self, id: &str) -> &Element {
        self.document.elements().find(|element| element.id == id).unwrap()
    }

    fn save(&self, name: &str) {
        let Ok(folder) = std::env::var("DESIGN_PREVIEW_DIR") else {
            return;
        };
        for (index, page) in self.document.pages.iter().enumerate() {
            let png = compasify_design::export::png(&self.document, page, &self.fonts, &Default::default(), 1.0, false);
            std::fs::write(format!("{folder}/{name}-{}.png", index + 1), png.unwrap()).unwrap();
        }
    }
}

fn poster() -> Value {
    json!([
        {"op": "update_page", "page": 1, "set": {"background": "#fff7ed"}},
        {"op": "add", "page": 1, "elements": [
            {"id": "band", "type": "shape", "shape": "rect", "x": 0, "y": 0, "w": 794, "h": 420,
             "fill": {"gradient": "linear", "angle": 45, "stops": [{"color": "#7c2d12", "at": 0}, {"color": "#ea580c", "at": 1}]}},
            {"id": "title", "type": "text", "x": 60, "y": 80, "w": 674, "text": "Lễ hội cà phê Đắk Lắk", "font": "Playfair Display", "size": 76, "weight": 700, "color": "#ffffff", "line_height": 1.05},
            {"id": "sub", "type": "text", "x": 60, "y": 330, "w": 500, "size": 22, "color": "#ffedd5",
             "runs": [{"text": "Thưởng thức "}, {"text": "hơn 40 loại hạt", "weight": 700}, {"text": " từ nông trại địa phương"}]},
            {"id": "badge", "type": "shape", "shape": "star", "x": 600, "y": 320, "w": 150, "h": 150, "fill": "#facc15", "text": "Vé 0₫", "size": 22, "weight": 700, "color": "#422006", "rotation": 12,
             "shadow": {"x": 0, "y": 6, "blur": 14, "color": "#00000055"}},
            {"id": "list", "type": "text", "x": 60, "y": 470, "w": 320, "size": 18, "list": "check", "line_height": 1.6, "text": "Rang xay tại chỗ\nLớp pha chế\nÂm nhạc buổi tối"},
            {"id": "chart", "type": "chart", "chart": "column", "x": 420, "y": 480, "w": 320, "h": 220, "labels": ["T6", "T7", "CN"], "series": [{"name": "Khách", "values": [1200, 2400, 1900]}], "palette": ["#ea580c"], "values": true},
            {"id": "table", "type": "table", "x": 60, "y": 720, "w": 460, "header": true, "header_fill": "#7c2d12", "stripe": "#ffedd5", "size": 16,
             "rows": [["Giờ", "Hoạt động"], ["09:00", "Khai mạc"], ["14:00", "Thi pha chế"], ["19:00", "Đêm nhạc"]]},
            {"id": "qr", "type": "qr", "value": "https://example.com", "x": 580, "y": 730, "w": 150},
            {"id": "line", "type": "line", "from": [60, 960], "to": [734, 960], "stroke": {"color": "#ea580c", "width": 4}, "end": "arrow"},
            {"id": "neon", "type": "text", "x": 60, "y": 990, "text": "Hẹn gặp bạn", "font": "Pacifico", "size": 44, "color": "#ea580c", "effect": {"type": "lift", "amount": 50}},
            {"id": "curve", "type": "text", "x": 440, "y": 990, "text": "Buôn Ma Thuột 2027", "size": 26, "weight": 700, "curve": 40, "color": "#7c2d12"},
            {"id": "icon", "type": "svg", "x": 660, "y": 170, "w": 70, "svg": "<svg viewBox='0 0 24 24' fill='none' stroke='#fff' stroke-width='2'><path d='M4 8h13v6a5 5 0 0 1-5 5H9a5 5 0 0 1-5-5z'/><path d='M17 9h2a2 2 0 0 1 0 5h-2'/></svg>"},
            {"id": "frame", "type": "image", "shape": "heart", "x": 330, "y": 620, "w": 80, "h": 80}
        ]}
    ])
}

#[test]
fn an_assistant_can_make_a_poster_in_one_call() {
    let mut desk = Desk::new();
    desk.ops(poster()).unwrap();
    desk.save("poster");

    let title = desk.get("title");
    assert!(title.h > 76.0 && title.text.is_none() && title.runs.is_some());
    let line = desk.get("line");
    assert_eq!((line.w, line.rotation), (674.0, 0.0));
    assert!((line.y + line.h / 2.0 - 960.0).abs() < 0.02);
    assert!(desk.get("curve").w > 100.0);
    assert!(
        desk.document
            .text()
            .contains("Thưởng thức hơn 40 loại hạt từ nông trại")
    );
    let problems = check(&desk.document, &desk.fonts);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(problems[0].ids, ["frame"]);
}

#[test]
fn a_design_keeps_its_look_on_other_paper() {
    let mut desk = Desk::new();
    desk.ops(poster()).unwrap();
    desk.ops(json!([{"op": "resize", "width": 1123, "height": 794}]))
        .unwrap();
    desk.save("resized");
    let band = desk.get("band");
    assert_eq!((band.x, band.w), (0.0, 1123.0));
    assert!(desk.get("title").size.unwrap() < 76.0);
    assert_eq!(desk.get("title").x, desk.get("list").x);
    assert_eq!(desk.get("title").x, desk.get("table").x);
    for element in desk.document.elements() {
        let [left, top, right, bottom] = element.bounds();
        assert!(
            left > -2.0 && top > -2.0 && right < 1125.0 && bottom < 796.0,
            "{}",
            element.id
        );
    }
}

#[test]
fn undo_is_the_difference_the_other_way() {
    let mut desk = Desk::new();
    desk.ops(poster()).unwrap();
    let before = desk.document.clone();
    desk.ops(json!([
        {"op": "update", "ids": ["title"], "set": {"text": "Khác", "color": null}},
        {"op": "remove", "ids": ["qr"]},
        {"op": "order", "ids": ["band"], "to": "front"},
        {"op": "add_page", "page": {"id": "second", "name": "Trang hai"}, "index": 0},
        {"op": "add", "page": "second", "elements": [{"type": "shape", "shape": "ellipse"}]},
        {"op": "update_design", "set": {"palette": ["#112233"]}}
    ]))
    .unwrap();
    let after = desk.document.clone();
    assert_ne!(before, after);
    let through_json = |ops: Vec<Op>| parse(serde_json::to_value(ops).unwrap()).unwrap();

    desk.run(through_json(diff(&after, &before)), false).unwrap();
    assert_eq!(desk.document, before);
    desk.run(through_json(diff(&before, &after)), false).unwrap();
    assert_eq!(desk.document, after);
    assert!(diff(&after, &after).is_empty());
}

#[test]
fn an_element_can_move_to_another_page_and_back() {
    let mut desk = Desk::new();
    desk.ops(json!([{"op": "add", "page": 1, "elements": [{"id": "a", "type": "text", "text": "A"}]}]))
        .unwrap();
    let before = desk.document.clone();
    let mut after = before.clone();
    let element = after.pages[0].elements.remove(0);
    after.pages.push(compasify_design::Page {
        id: "p2".into(),
        elements: vec![element],
        ..Default::default()
    });
    desk.run(diff(&before, &after), false).unwrap();
    assert_eq!(desk.document, after);
    desk.run(diff(&after, &before), false).unwrap();
    assert_eq!(desk.document, before);
}

#[test]
fn mistakes_are_explained_and_change_nothing() {
    let mut desk = Desk::new();
    let before = desk.document.clone();
    for (ops, says) in [
        (
            json!([{"op": "add", "page": 1, "elements": [{"type": "text", "text": "a", "colour": "#fff"}]}]),
            "colour",
        ),
        (
            json!([{"op": "add", "page": 1, "elements": [{"type": "text", "text": "a", "color": "red"}]}]),
            "#1d4ed8",
        ),
        (json!([{"op": "add", "page": 9, "elements": []}]), "page"),
        (
            json!([{"op": "update_page", "page": 1, "set": {"background": {"type": "linear"}}}]),
            "\"gradient\":\"linear\"",
        ),
        (
            json!([{"op": "add_page", "page": {"background": {"type": "linear"}}}]),
            "\"gradient\":\"linear\"",
        ),
        (json!([{"op": "update", "ids": ["nope"], "set": {"x": 1}}]), "nope"),
        (
            json!([{"op": "add", "page": 1, "elements": [{"type": "shape", "shape": "blob9"}]}]),
            "blob9",
        ),
        (
            json!([{"op": "add", "page": 1, "elements": [{"type": "image", "src": "https://x.test/a.png"}]}]),
            "asset:",
        ),
        (
            json!([{"op": "add", "page": 1, "elements": [{"type": "path", "view": [1, 1], "d": "M0 0\"/><script>"}]}]),
            "path data",
        ),
        (
            json!([{"op": "add", "page": 1, "elements": [{"id": "\"x", "type": "text", "text": "a"}]}]),
            "letters",
        ),
        (
            json!([{"op": "add", "page": 1, "elements": [{"type": "text", "text": "a", "link": "javascript:alert(1)"}]}]),
            "https://",
        ),
    ] {
        let error = desk.ops(ops).unwrap_err();
        assert!(error.contains(says), "{error}");
        assert_eq!(desk.document, before);
    }
}

#[test]
fn problems_a_designer_would_fix_are_found() {
    let mut desk = Desk::new();
    desk.ops(json!([{"op": "add", "page": 1, "elements": [
        {"id": "pale", "type": "text", "text": "Khó đọc", "color": "#eeeeee", "x": 10, "y": 10},
        {"id": "a", "type": "text", "text": "Chồng lên nhau", "size": 30, "x": 100, "y": 200},
        {"id": "b", "type": "text", "text": "Chồng lên nhau", "size": 30, "x": 110, "y": 210},
        {"id": "off", "type": "text", "text": "Ngoài lề phải", "size": 30, "x": 700, "y": 400},
        {"id": "gone", "type": "shape", "shape": "rect", "x": 2000, "y": 0},
        {"id": "tight", "type": "shape", "shape": "rect", "w": 100, "h": 20, "x": 300, "y": 600, "fill": "#000000", "color": "#ffffff", "text": "Nhiều chữ hơn chỗ có", "size": 24},
        {"id": "cut", "type": "text", "text": "Nghiêngngả", "size": 60, "x": 20, "y": 800, "w": 90},
        {"id": "card", "type": "shape", "shape": "rect", "w": 260, "h": 80, "x": 40, "y": 950, "fill": "#ffffff", "text": "Tăng trưởng khách hàng", "size": 20},
        {"id": "mark", "type": "svg", "svg": "<svg viewBox='0 0 1 1'><circle r='1'/></svg>", "x": 60, "y": 970, "w": 40, "h": 40},
        {"id": "covered", "type": "text", "text": "Khuất", "x": 420, "y": 720},
        {"id": "cover", "type": "shape", "shape": "rect", "fill": "#ffffff", "x": 400, "y": 700, "w": 200, "h": 100}
    ]}]))
    .unwrap();
    let problems = check(&desk.document, &desk.fonts);
    for (id, says) in [
        ("pale", "hard to read"),
        ("a", "overlap"),
        ("off", "runs off"),
        ("gone", "outside"),
        ("tight", "taller"),
        ("cut", "cut in two"),
        ("covered", "hidden behind"),
        ("card", "lies over letters"),
    ] {
        assert!(
            problems.iter().any(|p| p.ids[0] == id && p.problem.contains(says)),
            "{id}: {problems:#?}"
        );
    }
}

#[test]
fn files_come_out_for_print_and_screen() {
    let mut desk = Desk::new();
    desk.ops(poster()).unwrap();
    let pixel = Arc::new(include_bytes!("pixel.png").to_vec());
    let assets = [("7".to_owned(), pixel)].into_iter().collect();
    desk.ops(json!([{"op": "update", "ids": ["frame"], "set": {"src": "asset:7", "filter": {"duotone": ["#000000", "#ff0000"]}}}]))
        .unwrap();
    let page = &desk.document.pages[0];
    use compasify_design::export::{PdfOptions, jpeg, pdf, png, svg};
    assert!(
        png(&desk.document, page, &desk.fonts, &assets, 2.0, true)
            .unwrap()
            .starts_with(b"\x89PNG")
    );
    assert!(
        jpeg(&desk.document, page, &desk.fonts, &assets, 1.0, 85)
            .unwrap()
            .starts_with(&[0xff, 0xd8])
    );
    let file = pdf(
        &desk.document,
        &[page],
        "Áp phích",
        &desk.fonts,
        &assets,
        PdfOptions {
            bleed: true,
            crop_marks: true,
        },
    )
    .unwrap();
    assert!(file.starts_with(b"%PDF"));
    // A4 is 595.28 by 841.89 points, whatever its size in pixels was rounded to.
    let mut a4 = desk.document.clone();
    (a4.width, a4.height, a4.unit) = (794.0, 1123.0, compasify_design::Unit::Mm);
    let plain = pdf(
        &a4,
        &[page],
        "A4",
        &desk.fonts,
        &assets,
        PdfOptions {
            bleed: false,
            crop_marks: false,
        },
    )
    .unwrap();
    let text = String::from_utf8_lossy(&plain);
    assert!(
        text.contains("595.27") && text.contains("841.88"),
        "{:?}",
        text.find("MediaBox").map(|at| &text[at..at + 40])
    );
    if let Ok(folder) = std::env::var("DESIGN_PREVIEW_DIR") {
        std::fs::write(format!("{folder}/poster.pdf"), &file).unwrap();
    }
    let alone = svg(&desk.document, page, &desk.fonts, &assets, |_| "QUJD".into());
    assert!(alone.contains("data:image/png;base64,QUJD") && !alone.contains("asset:"));
}

#[test]
fn sizes_are_read_from_image_files() {
    assert_eq!(
        compasify_design::image_size(include_bytes!("pixel.png")),
        Some((2.0, 1.0))
    );
    assert_eq!(compasify_design::image_size(b"nothing"), None);
}

#[test]
fn kinds_have_a_size_when_none_is_given() {
    let mut desk = Desk::new();
    desk.ops(json!([{"op": "add", "page": 1, "elements": [
        {"id": "s", "type": "shape", "shape": "ellipse"},
        {"id": "q", "type": "qr", "value": "a", "w": 90},
        {"id": "i", "type": "svg", "h": 50, "svg": "<svg viewBox='0 0 20 10'><path d='M0 0h20v10z'/></svg>"}
    ]}]))
    .unwrap();
    assert_eq!(desk.get("s").kind, Kind::Shape);
    assert_eq!((desk.get("s").w, desk.get("s").h), (200.0, 200.0));
    assert_eq!((desk.get("q").w, desk.get("q").h), (90.0, 90.0));
    assert_eq!((desk.get("i").w, desk.get("i").h), (100.0, 50.0));
}

#[test]
fn a_page_is_copied_for_every_row_of_a_list() {
    let mut desk = Desk::new();
    desk.ops(json!([
        {"op": "add", "page": 1, "elements": [
            {"id": "name", "type": "text", "text": "Chào {{name}}", "group": "card"},
            {"id": "code", "type": "qr", "value": "https://x.test/{{code}}", "group": "card"},
            {"id": "photo", "type": "image", "name": "{{photo}}"}
        ]},
        {"op": "copy_page", "page": 1, "rows": [
            {"name": "An", "code": "1", "photo": "asset:5"},
            {"name": "Bình \"B\"", "code": "2", "photo": "asset:6"}
        ]}
    ]))
    .unwrap();
    assert_eq!(desk.document.pages.len(), 3);
    let [name, code, photo] = &desk.document.pages[2].elements[..] else {
        panic!()
    };
    assert_eq!(name.plain_text(), "Chào Bình \"B\"");
    assert_eq!(code.value.as_deref(), Some("https://x.test/2"));
    assert_eq!(photo.src.as_deref(), Some("asset:6"));
    assert_ne!(name.group, desk.document.pages[1].elements[0].group);
    assert_eq!(name.group, code.group);
}

#[test]
fn small_requests_cannot_ask_for_endless_work() {
    let mut desk = Desk::new();
    desk.ops(json!([{"op": "add", "page": 1, "elements": [
        {"id": "a", "type": "text", "text": "{{a}} {{ b }} {{none}}"},
        {"id": "b", "type": "shape", "shape": "rect", "x": 10, "y": 10, "w": 10, "h": 10},
        {"id": "c", "type": "shape", "shape": "rect", "x": 50, "y": 10, "w": 10, "h": 10}
    ]}]))
    .unwrap();

    // Values are put in once and not searched for more places.
    desk.ops(json!([{"op": "copy_page", "page": 1, "rows": [{"a": "{{b}}{{b}}", "b": "x"}]}]))
        .unwrap();
    assert_eq!(desk.document.pages[1].elements[0].plain_text(), "{{b}}{{b}} x {{none}}");
    let long = "x".repeat(200_000);
    let rows: Vec<_> = (0..100).map(|_| json!({"a": long})).collect();
    let error = desk
        .ops(json!([{"op": "copy_page", "page": 1, "rows": rows}]))
        .unwrap_err();
    assert!(error.contains("too much") || error.contains("characters"), "{error}");

    let far = json!([{"op": "distribute", "ids": ["b", "c"], "axis": "horizontal", "gap": 1e308}]);
    assert!(desk.ops(far).unwrap_err().contains("gap"));
    let chart = |value: f64| {
        json!([{"op": "add", "page": 1, "elements": [
            {"type": "chart", "chart": "column", "labels": ["a"], "series": [{"values": [value]}]}
        ]}])
    };
    assert!(desk.ops(chart(1e300)).unwrap_err().contains("1e15"));
    desk.ops(chart(5e-324)).unwrap();
    let page = &desk.document.pages[0];
    compasify_design::export::png(&desk.document, page, &desk.fonts, &Default::default(), 0.2, false).unwrap();

    let many: Vec<_> = (0..400)
        .map(|_| json!({"type": "text", "text": "same place", "x": 5, "y": 5}))
        .collect();
    desk.ops(json!([{"op": "add", "page": 1, "elements": many}])).unwrap();
    assert_eq!(compasify_design::check(&desk.document, &desk.fonts).len(), 200);

    let mut huge = include_bytes!("pixel.png").to_vec();
    assert!(compasify_design::export::can_open(&huge));
    huge[16..24].copy_from_slice(&[0, 0, 0xc3, 0x50, 0, 0, 0xc3, 0x50]);
    assert!(!compasify_design::export::can_open(&huge));
}

#[test]
fn drawings_load_nothing_from_elsewhere() {
    for value in [
        "image-set('https://x.test/a.png' 1x)",
        "u\\72l(https://x.test/a.png)",
        "url(https://x.test/a.png)",
    ] {
        for key in ["mask", "clip-path", "fill"] {
            let source = format!(r##"<svg viewBox="0 0 1 1"><g {key}="{value}"/></svg>"##);
            let clean = compasify_design::clean_svg(&source).unwrap();
            assert!(
                !clean.contains("x.test") || (key == "fill" && value.starts_with("image-set")),
                "{clean}"
            );
        }
    }
    let kept = compasify_design::clean_svg(r##"<svg viewBox="0 0 1 1"><g mask="url(#m)" clip-path="url(#c)"/></svg>"##)
        .unwrap();
    assert!(kept.contains("url(#m)") && kept.contains("url(#c)"), "{kept}");
}

#[test]
fn text_is_cleared_and_a_needless_page_is_accepted() {
    let mut desk = Desk::new();
    desk.ops(json!([{"op": "add", "page": 1, "elements": [
        {"id": "card", "type": "shape", "shape": "rect", "text": "Tăng trưởng"}
    ]}]))
    .unwrap();
    desk.ops(json!([{"op": "update", "page": 1, "ids": ["card"], "set": {"text": null, "fill": "#ffffff"}}]))
        .unwrap();
    assert!(!desk.get("card").has_text());
    desk.ops(json!([{"op": "remove", "page": 1, "ids": ["card"]}])).unwrap();
    assert!(desk.document.pages[0].elements.is_empty());
}
