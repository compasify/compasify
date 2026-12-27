use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::actions::projects::create::{CreateProjectParams, create_project};
use app::models::{
    DefaultAssignee, OrgRole, Organization, OrganizationMember, Page, PersonalApiToken, Project, ProjectTemplate, User,
};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use laravel::db::Json as DbJson;
use laravel::http::StatusCode;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const PIXEL: &[u8] = include_bytes!("../../crates/compasify-design/tests/pixel.png");

struct Studio {
    app: Application,
    owner: User,
    project: Project,
    token: String,
}

async fn token_for(user: &User, scopes: &[&str]) -> laravel::Result<String> {
    let raw = format!("jc_test_{}", laravel::str::random(32));
    create!(PersonalApiToken {
        user_id: user.id,
        name: "designs",
        token_prefix: &raw[..12],
        token_hash: &hex::encode(Sha256::digest(raw.as_bytes())),
        scopes: DbJson(scopes.iter().map(|scope| (*scope).to_owned()).collect()),
        last_used_at: None,
        expires_at: None,
    })
    .await?;
    Ok(raw)
}

impl Studio {
    async fn open(app: Application) -> laravel::Result<Self> {
        let owner = User::factory().create().await?;
        let org = create_organization_with_defaults(&owner, "Studio", None).await?;
        let org = Organization::find_or_fail(org.id).await?;
        let project = create_project(CreateProjectParams {
            organization: &org,
            creator: &owner,
            key: "STU",
            name: "Studio",
            description: None,
            template: ProjectTemplate::Kanban,
            lead_id: Some(owner.id),
            default_assignee: DefaultAssignee::Unassigned,
            avatar_color: None,
            permission_scheme_id: None,
            category_id: None,
            notification_scheme_id: None,
        })
        .await?;
        let token = token_for(&owner, &["read:docs", "write:docs"]).await?;
        Ok(Self {
            app,
            owner,
            project,
            token,
        })
    }

    async fn api_post(&self, path: &str, body: Value) -> (StatusCode, Value) {
        let response = self
            .app
            .post(format!("/api/v1/{path}"))
            .token(&self.token)
            .json(body)
            .await;
        (response.status(), response.json())
    }

    async fn api_get(&self, path: &str) -> (StatusCode, Value) {
        let response = self.app.get(format!("/api/v1/{path}")).token(&self.token).await;
        (response.status(), response.json())
    }

    async fn design(&self, elements: Value) -> u64 {
        let (status, made) = self
            .api_post(
                "design",
                json!({ "project_id": self.project.id, "title": "Áp phích", "width": 600, "height": 800,
                        "ops": [{ "op": "add", "page": 1, "elements": elements }] }),
            )
            .await;
        assert_eq!(status, 201, "{made}");
        assert!(made.get("error").is_none(), "{made}");
        made["page_id"].as_u64().unwrap()
    }
}

#[laravel::test(app = app::testing::create)]
async fn an_assistant_makes_checks_and_corrects_a_design(app: Application) -> laravel::Result<()> {
    let studio = Studio::open(app).await?;
    let id = studio
        .design(json!([
            { "id": "title", "type": "text", "text": "Hội chợ xuân", "x": 40, "y": 40, "w": 520, "size": 60, "font": "Playfair Display" },
            { "id": "cup", "type": "svg", "icon": "duotone/coffee", "x": 40, "y": 300, "w": 60, "color": "#a4431c" },
            { "id": "pale", "type": "text", "text": "Mờ quá", "x": 40, "y": 400, "color": "#eeeeee" }
        ]))
        .await;

    let page = Page::find_or_fail(id).await?;
    assert_eq!(page.content_type.as_str(), "design");
    assert!(
        page.content_stripped
            .as_deref()
            .unwrap_or_default()
            .contains("Hội chợ xuân")
    );

    let (_, read) = studio.api_get(&format!("docs/{id}/design")).await;
    assert_eq!(read["document"]["width"], 600.0);
    assert!(
        read["document"]["pages"][0]["elements"][1]["svg"]
            .as_str()
            .unwrap()
            .contains("<path")
    );

    let (_, found) = studio.api_get(&format!("docs/{id}/design/check")).await;
    assert_eq!(found["problems"][0]["ids"][0], "pale");
    let (status, fixed) = studio
        .api_post(
            &format!("docs/{id}/design"),
            json!({ "ops": [{ "op": "update", "ids": ["pale"], "set": { "color": "#111827" } }] }),
        )
        .await;
    assert_eq!(status, 200);
    assert_eq!(fixed["problem_count"], 0);
    assert!(fixed["boxes"]["pale"][3].as_f64().unwrap() > 10.0);

    let (status, refused) = studio
        .api_post(
            &format!("docs/{id}/design"),
            json!({ "ops": [{ "op": "update", "ids": ["pale"], "set": { "x": 5 } }, { "op": "remove", "ids": ["ghost"] }] }),
        )
        .await;
    assert_eq!(status, 422);
    assert!(refused.to_string().contains("ghost"));
    let (_, read) = studio.api_get(&format!("docs/{id}/design")).await;
    assert_eq!(read["document"]["pages"][0]["elements"][2]["x"], 40.0);

    let picture = studio
        .app
        .get(format!("/api/v1/docs/{id}/design/preview?width=300"))
        .token(&studio.token)
        .await;
    picture.assert_status(200);
    assert!(picture.text().contains("PNG"));
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn edits_made_at_the_same_time_are_all_kept(app: Application) -> laravel::Result<()> {
    let studio = Studio::open(app).await?;
    let id = studio
        .design(json!([
            { "id": "a", "type": "shape", "shape": "rect", "x": 0, "y": 0, "w": 50, "h": 50 },
            { "id": "b", "type": "shape", "shape": "rect", "x": 100, "y": 0, "w": 50, "h": 50 }
        ]))
        .await;
    let send = |client: &str, ops: Value| {
        studio
            .app
            .post(format!("/docs/{id}/design"))
            .acting_as(&studio.owner)
            .header("Accept", "application/json")
            .json(json!({ "client": client, "ops": ops }))
    };
    send("tab-1", json!([{ "op": "remove", "ids": ["a"] }]))
        .await
        .assert_status(200);
    // The second tab still shows the removed shape; the rest of its edit counts.
    let second = send(
        "tab-2",
        json!([{ "op": "update", "ids": ["a", "b"], "set": { "y": 70 } }]),
    )
    .await;
    second.assert_status(200);
    assert_eq!(
        second.json()["ops"],
        json!([{ "op": "update", "ids": ["b"], "set": { "y": 70.0 } }])
    );

    let (_, read) = studio.api_get(&format!("docs/{id}/design")).await;
    assert_eq!(read["document"]["pages"][0]["elements"].as_array().unwrap().len(), 1);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn pictures_belong_to_the_page_and_follow_a_copy(app: Application) -> laravel::Result<()> {
    let studio = Studio::open(app).await?;
    let id = studio.design(json!([])).await;
    let other = studio.design(json!([])).await;
    let (status, image) = studio
        .api_post(
            &format!("docs/{id}/design/images"),
            json!({ "data": STANDARD.encode(PIXEL), "name": "photo" }),
        )
        .await;
    assert_eq!(status, 201, "{image}");
    let src = image["src"].as_str().unwrap();
    let ops = json!({ "ops": [{ "op": "add", "page": 1, "elements": [{ "id": "p", "type": "image", "src": src, "w": 100 }] }] });

    let (status, _) = studio.api_post(&format!("docs/{other}/design"), ops.clone()).await;
    assert_eq!(status, 422);
    let (status, placed) = studio.api_post(&format!("docs/{id}/design"), ops).await;
    assert_eq!(status, 200, "{placed}");
    assert_eq!(placed["boxes"]["p"], json!([0.0, 0.0, 100.0, 50.0]));

    for format in ["pdf", "png", "jpg", "svg"] {
        let file = studio
            .app
            .get(format!("/docs/{id}/design/export?format={format}"))
            .acting_as(&studio.owner)
            .await;
        file.assert_status(200);
        assert!(file.text().len() > 100, "{format}");
    }

    let copy = studio
        .app
        .post(format!("/docs/{id}/duplicate"))
        .acting_as(&studio.owner)
        .header("Accept", "application/json")
        .json(json!({}))
        .await;
    let copy_id = Page::query()
        .order_by(Page::id.desc())
        .first()
        .await?
        .map(|page| page.id)
        .filter(|copied| *copied > other)
        .unwrap_or_else(|| panic!("{}", copy.text()));
    let (_, read) = studio.api_get(&format!("docs/{copy_id}/design")).await;
    let copied = read["document"]["pages"][0]["elements"][0]["src"].as_str().unwrap();
    assert!(copied.starts_with("asset:") && copied != src);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn an_earlier_state_can_be_brought_back(app: Application) -> laravel::Result<()> {
    let studio = Studio::open(app).await?;
    let id = studio
        .design(json!([{ "id": "t", "type": "text", "text": "Bản đầu" }]))
        .await;
    let (status, kept) = studio
        .api_post(&format!("docs/{id}/design/versions"), json!({ "name": "Đã duyệt" }))
        .await;
    assert_eq!(status, 201);
    studio
        .api_post(
            &format!("docs/{id}/design"),
            json!({ "ops": [{ "op": "remove", "ids": ["t"] }] }),
        )
        .await;
    let (status, restored) = studio
        .api_post(&format!("docs/{id}/design/versions/{}/restore", kept["id"]), json!({}))
        .await;
    assert_eq!(status, 200);
    assert_eq!(restored["document"]["pages"][0]["elements"][0]["id"], "t");
    assert_eq!(restored["undo"], json!([{ "op": "remove", "ids": ["t"] }]));

    let (_, listed) = studio.api_get(&format!("docs/{id}/design/versions")).await;
    let named = listed["versions"].as_array().unwrap();
    let named = named.iter().find(|version| version["name"] == "Đã duyệt").unwrap();
    assert_eq!(named["author"], json!(studio.owner.name));

    for (wanted, status) in [("1,1,1-1", 200), ("9", 422)] {
        let (answered, read) = studio.api_get(&format!("docs/{id}/design?page={wanted}")).await;
        assert_eq!(answered, status, "{read}");
        if status == 200 {
            assert_eq!(read["document"]["pages"].as_array().unwrap().len(), 1);
        }
    }
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn outsiders_and_read_only_keys_cannot_change_designs(app: Application) -> laravel::Result<()> {
    let studio = Studio::open(app).await?;
    let id = studio.design(json!([])).await;
    let stranger = User::factory().create().await?;
    create_organization_with_defaults(&stranger, "Elsewhere", None).await?;
    for path in ["design", "design/preview", "design/export", "design/versions"] {
        studio
            .app
            .get(format!("/docs/{id}/{path}"))
            .acting_as(&stranger)
            .header("Accept", "application/json")
            .await
            .assert_status(404);
    }
    let reader = token_for(&studio.owner, &["read:docs"]).await?;
    studio
        .app
        .post(format!("/api/v1/docs/{id}/design"))
        .token(&reader)
        .json(json!({ "ops": [] }))
        .await
        .assert_status(403);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn only_admins_change_the_brand_kit(app: Application) -> laravel::Result<()> {
    let studio = Studio::open(app).await?;
    let member = User::factory().create().await?;
    create!(OrganizationMember {
        organization_id: studio.project.organization_id,
        user_id: member.id,
        role: OrgRole::Member,
    })
    .await?;
    let save = |user: &User, color: &str| {
        studio
            .app
            .put("/design/brand")
            .acting_as(user)
            .header("Accept", "application/json")
            .json(json!({ "kit": { "colors": [{ "name": "Chính", "color": color }], "heading_font": "Lora" } }))
    };
    save(&member, "#112233").await.assert_status(403);
    save(&studio.owner, "red").await.assert_status(422);
    save(&studio.owner, "#112233").await.assert_status(200);
    let (_, brand) = studio.api_get("design/brand").await;
    assert_eq!(brand["kit"]["colors"][0]["color"], "#112233");
    assert_eq!(brand["fonts"].as_array().unwrap().len(), 25);

    let (_, icons) = studio.api_get("design/icons?q=coffee&style=solid&limit=3").await;
    assert_eq!(icons["icons"][0]["icon"], "solid/coffee");
    Ok(())
}
