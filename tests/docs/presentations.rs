use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{Page, PageAsset, User};
use laravel::http::client::Attachment;
use laravel::storage;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

/// Two slides with texts, shapes, a table, charts and three pictures, as `compasify_slides` writes them.
const SAMPLE: &[u8] = include_bytes!("../../crates/compasify-slides/tests/sample.pptx");

struct Deck<'a> {
    app: &'a Application,
    owner: &'a User,
    id: u64,
}

impl<'a> Deck<'a> {
    async fn new(app: &'a Application, owner: &'a User) -> Self {
        let page: Value = app
            .post("/docs")
            .acting_as(owner)
            .header("Accept", "application/json")
            .json(json!({ "content_type": "presentation" }))
            .await
            .assert_status(201)
            .json();
        assert_eq!(page["content_type"], "presentation");
        assert_eq!(page["title"], "Untitled presentation");
        let id = page["id"].as_u64().unwrap();
        Self { app, owner, id }
    }

    async fn show(&self) -> Value {
        self.app
            .get(format!("/docs/{}/design", self.id))
            .acting_as(self.owner)
            .header("Accept", "application/json")
            .await
            .assert_status(200)
            .json()
    }

    async fn edit(&self, ops: Value) -> Value {
        self.app
            .post(format!("/docs/{}/design", self.id))
            .acting_as(self.owner)
            .header("Accept", "application/json")
            .json(json!({ "ops": ops }))
            .await
            .assert_status(200)
            .json()
    }

    async fn import(&self, file: Vec<u8>) -> TestResponse {
        self.app
            .post(format!("/docs/{}/design/import", self.id))
            .acting_as(self.owner)
            .header("Accept", "application/json")
            .attach("file", Attachment::from_data(file, "deck.pptx"))
            .await
    }

    async fn exports_powerpoint(&self) {
        let file = self
            .app
            .get(format!("/docs/{}/design/export?format=pptx", self.id))
            .acting_as(self.owner)
            .await;
        file.assert_status(200).assert_header(
            "content-type",
            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        );
        assert!(file.text().starts_with("PK"));
    }
}

#[laravel::test(app = app::testing::create)]
async fn slides_come_from_powerpoint_and_go_back(app: Application) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    let owner = User::factory().create().await?;
    create_organization_with_defaults(&owner, "Slide Org", None).await?;

    let deck = Deck::new(&app, &owner).await;
    let blank = deck.show().await;
    assert_eq!(blank["version"], 0);
    assert_eq!(blank["document"]["width"], 1280.0);
    assert_eq!(blank["document"]["height"], 720.0);
    deck.edit(json!([{ "op": "add", "page": 1, "elements": [{ "type": "text", "text": "Bản cũ" }] }]))
        .await;

    let imported: Value = deck.import(SAMPLE.to_vec()).await.assert_status(200).json();
    assert_eq!(imported["lost"], json!([]));
    assert!(!imported["undo"].as_array().unwrap().is_empty());

    let shown = deck.show().await;
    let slides = shown["document"]["pages"].as_array().unwrap();
    assert_eq!(slides.len(), 2);
    assert_eq!(slides[0]["notes"], "Chào mọi người\nGiới thiệu");
    let stored: Vec<String> = PageAsset::query()
        .filter(PageAsset::page_id.eq(deck.id))
        .get()
        .await?
        .iter()
        .map(|asset| format!("asset:{}", asset.id))
        .collect();
    let mut used: Vec<&str> = slides
        .iter()
        .flat_map(|slide| slide["elements"].as_array().unwrap())
        .filter_map(|element| element["src"].as_str())
        .collect();
    used.sort_unstable();
    assert_eq!(used.len(), 3);
    assert!(used.iter().all(|source| stored.iter().any(|asset| asset == source)));
    deck.exports_powerpoint().await;

    // The page is found by the words on its slides, and what was there before can be brought back.
    let page = Page::find_or_fail(deck.id).await?;
    let words = page.content_stripped.unwrap_or_default();
    assert!(
        words.contains("Kế hoạch quý 3") && words.contains("Bên trong"),
        "{words}"
    );
    let versions: Value = app
        .get(format!("/docs/{}/design/versions", deck.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await
        .json();
    assert_eq!(versions["versions"].as_array().unwrap().len(), 1);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn a_file_that_is_not_powerpoint_changes_nothing(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    create_organization_with_defaults(&owner, "Slide Org", None).await?;
    let deck = Deck::new(&app, &owner).await;
    deck.import(b"not a presentation".to_vec()).await.assert_status(422);
    assert_eq!(deck.show().await["version"], 0);

    let stranger = User::factory().create().await?;
    create_organization_with_defaults(&stranger, "Other Org", None).await?;
    let other = Deck {
        app: &app,
        owner: &stranger,
        id: deck.id,
    };
    let refused = other.import(b"not a presentation".to_vec()).await.status();
    assert!(refused == 403 || refused == 404, "{refused}");
    Ok(())
}
