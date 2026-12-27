use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    Notification, OrgRole, Organization, OrganizationMember, Page, PageAccess, PermissionScheme, Project, ProjectRole,
    ProjectRoleAssignment, SubjectType, User,
};
use compasify_chat::events::ChatChanged;
use compasify_chat::models::{ChatAttachment, ChatConversation, ChatMessage};
use laravel::broadcast;
use laravel::http::client::Attachment;
use laravel::model::{create, update};
use laravel::storage;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

async fn member(org: &Organization, name: &str, role: OrgRole) -> laravel::Result<User> {
    let mut user = User::factory().create().await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: user.id,
        role,
        joined_at: laravel::now(),
    })
    .await?;
    update!(user {
        name: name,
        active_organization_id: Some(org.id),
    })
    .await?;
    Ok(user)
}

async fn company() -> laravel::Result<(Organization, User)> {
    let mut admin = User::factory().create().await?;
    let org = create_organization_with_defaults(&admin, "Chat Company", Some("chat-company")).await?;
    update!(admin {
        name: "Admin",
        active_organization_id: Some(org.id),
    })
    .await?;
    Ok((org, admin))
}

fn text(value: &str) -> Value {
    json!({ "type": "doc", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": value }] }] })
}

fn mention(user: &User, value: &str) -> Value {
    json!({ "type": "doc", "content": [{ "type": "paragraph", "content": [
        { "type": "mention", "attrs": { "id": format!("user:{}", user.id), "label": user.name } },
        { "type": "text", "text": format!(" {value}") }
    ] }] })
}

async fn channel(app: &Application, owner: &User, name: &str, private: bool, people: &[u64]) -> u64 {
    let made: Value = app
        .post("/chat/channels")
        .acting_as(owner)
        .json(json!({ "name": name, "is_private": private, "user_ids": people }))
        .await
        .assert_created()
        .json();
    made["id"].as_u64().unwrap()
}

async fn send(app: &Application, author: &User, conversation: u64, client_id: &str, body: Value) -> Value {
    let sent: Value = app
        .post(format!("/chat/{conversation}/messages"))
        .acting_as(author)
        .json(json!({ "client_id": client_id, "body_json": body }))
        .await
        .assert_created()
        .json();
    sent["message"].clone()
}

#[laravel::test]
async fn private_conversations_do_not_exist_for_outsiders_even_admins(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let _broadcasts = broadcast::fake();
    let (org, admin) = company().await?;
    let an = member(&org, "An", OrgRole::Member).await?;
    let binh = member(&org, "Bình", OrgRole::Member).await?;
    let secret = channel(&app, &an, "secret", true, &[binh.id]).await;
    let message = send(&app, &an, secret, "a1", text("quarterly numbers")).await;
    let file: Value = app
        .post(format!("/chat/{secret}/attachments"))
        .acting_as(&an)
        .attach(
            "file",
            Attachment::from_data(b"numbers".as_slice(), "numbers.txt").mime("text/plain"),
        )
        .await
        .assert_created()
        .json();
    app.post(format!("/chat/{secret}/messages"))
        .acting_as(&an)
        .json(json!({ "client_id": "a2", "body_json": text(""), "attachment_ids": [file["id"]] }))
        .await
        .assert_created();

    for path in [
        format!("/chat/{secret}"),
        format!("/chat/{secret}/details"),
        format!("/chat/{secret}/messages"),
        format!("/chat/{secret}/changes?after=0"),
        format!("/chat/{secret}/pins"),
        format!("/chat/messages/{}/replies", message["id"]),
        format!("/chat/attachments/{}", file["id"]),
        format!("/chat/people?conversation_id={secret}"),
    ] {
        app.get(&path).acting_as(&binh).await.assert_ok();
        app.get(&path).acting_as(&admin).await.assert_not_found();
    }
    app.post(format!("/chat/{secret}/join"))
        .acting_as(&admin)
        .await
        .assert_not_found();
    app.post(format!("/chat/{secret}/messages"))
        .acting_as(&admin)
        .json(json!({ "client_id": "x", "body_json": text("hi") }))
        .await
        .assert_not_found();
    let found: Value = app
        .get("/chat/search?q=quarterly")
        .acting_as(&admin)
        .await
        .assert_ok()
        .json();
    assert_eq!(found["messages"], json!([]));
    let found: Value = app
        .get("/chat/search?q=quarterly")
        .acting_as(&binh)
        .await
        .assert_ok()
        .json();
    assert_eq!(found["messages"][0]["id"], message["id"]);

    // Removed people lose the messages, the files and the signals at once.
    app.delete(format!("/chat/{secret}/members/{}", binh.id))
        .acting_as(&an)
        .await
        .assert_no_content();
    app.get(format!("/chat/{secret}/messages"))
        .acting_as(&binh)
        .await
        .assert_not_found();
    app.get(format!("/chat/attachments/{}", file["id"]))
        .acting_as(&binh)
        .await
        .assert_not_found();
    Ok(())
}

#[laravel::test]
async fn guests_and_people_of_other_organizations_have_no_chat(app: Application) -> laravel::Result<()> {
    let _broadcasts = broadcast::fake();
    let (org, admin) = company().await?;
    let guest = member(&org, "Guest", OrgRole::Guest).await?;
    let general = channel(&app, &admin, "general", false, &[guest.id]).await;
    let guest_view = app.get(format!("/chat/{general}/messages")).acting_as(&guest).await;
    assert_ne!(guest_view.status(), 200);

    let mut stranger = User::factory().create().await?;
    let other = create_organization_with_defaults(&stranger, "Other", Some("other-company")).await?;
    update!(stranger {
        active_organization_id: Some(other.id)
    })
    .await?;
    app.get(format!("/chat/{general}/messages"))
        .acting_as(&stranger)
        .await
        .assert_not_found();
    app.post("/chat/direct")
        .acting_as(&stranger)
        .json(json!({ "user_ids": [admin.id] }))
        .await
        .assert_unprocessable();
    Ok(())
}

#[laravel::test]
async fn sending_twice_keeps_one_message_and_catching_up_returns_what_changed(app: Application) -> laravel::Result<()> {
    let broadcasts = broadcast::fake();
    let (org, admin) = company().await?;
    let an = member(&org, "An", OrgRole::Member).await?;
    let general = channel(&app, &admin, "general", false, &[]).await;

    app.post(format!("/chat/{general}/messages"))
        .acting_as(&an)
        .json(json!({ "client_id": "early", "body_json": text("not joined") }))
        .await
        .assert_forbidden();
    app.post(format!("/chat/{general}/join"))
        .acting_as(&an)
        .await
        .assert_no_content();

    let first = send(&app, &admin, general, "one", text("hello")).await;
    let again: Value = app
        .post(format!("/chat/{general}/messages"))
        .acting_as(&admin)
        .json(json!({ "client_id": "one", "body_json": text("hello") }))
        .await
        .assert_ok()
        .json();
    assert_eq!(again["message"]["id"], first["id"]);
    assert_eq!(ChatMessage::query().count().await?, 1);
    broadcasts.assert_broadcasted_where::<ChatChanged>(|sent| {
        sent.payload["what"] == "sent"
            && sent.channels.contains(&format!("private-users.{}", an.id))
            && !sent.payload.to_string().contains("hello")
    });

    let list: Value = app.get("/chat/conversations").acting_as(&an).await.assert_ok().json();
    assert_eq!(list["conversations"][0]["unread"], 1);
    let page: Value = app
        .get(format!("/chat/{general}/messages"))
        .acting_as(&an)
        .await
        .assert_ok()
        .json();
    let change = page["change"].as_i64().unwrap();
    assert_eq!(page["messages"].as_array().unwrap().len(), 1);

    let id = first["id"].as_u64().unwrap();
    app.patch(format!("/chat/messages/{id}"))
        .acting_as(&an)
        .json(json!({ "body_json": text("not mine") }))
        .await
        .assert_forbidden();
    app.patch(format!("/chat/messages/{id}"))
        .acting_as(&admin)
        .json(json!({ "body_json": text("hello all") }))
        .await
        .assert_ok();
    app.put(format!("/chat/messages/{id}/reactions"))
        .acting_as(&an)
        .json(json!({ "emoji": "👍", "on": true }))
        .await
        .assert_ok();
    app.put(format!("/chat/messages/{id}/reactions"))
        .acting_as(&an)
        .json(json!({ "emoji": "bad", "on": true }))
        .await
        .assert_unprocessable();
    let news: Value = app
        .get(format!("/chat/{general}/changes?after={change}"))
        .acting_as(&an)
        .await
        .assert_ok()
        .json();
    assert_eq!(news["messages"].as_array().unwrap().len(), 1);
    assert_eq!(news["messages"][0]["edited"], true);
    assert_eq!(
        news["messages"][0]["reactions"],
        json!([{ "emoji": "👍", "user_ids": [an.id] }])
    );

    app.put(format!("/chat/{general}/read"))
        .acting_as(&an)
        .json(json!({ "seq": page["last_seq"] }))
        .await
        .assert_no_content();
    let list: Value = app.get("/chat/conversations").acting_as(&an).await.assert_ok().json();
    assert_eq!(list["conversations"][0]["unread"], 0);

    app.delete(format!("/chat/messages/{id}"))
        .acting_as(&admin)
        .await
        .assert_ok();
    let page: Value = app
        .get(format!("/chat/{general}/messages"))
        .acting_as(&an)
        .await
        .assert_ok()
        .json();
    assert_eq!(page["messages"][0]["deleted"], true);
    assert_eq!(page["messages"][0]["body"], Value::Null);
    let found: Value = app.get("/chat/search?q=hello").acting_as(&an).await.assert_ok().json();
    assert_eq!(found["messages"], json!([]));
    Ok(())
}

#[laravel::test]
async fn older_pages_and_the_page_around_a_message_are_complete(app: Application) -> laravel::Result<()> {
    let _broadcasts = broadcast::fake();
    let (_, admin) = company().await?;
    let general = channel(&app, &admin, "general", false, &[]).await;
    let mut ids = Vec::new();
    for n in 0..70 {
        let sent = send(&app, &admin, general, &format!("m{n}"), text(&format!("message {n}"))).await;
        ids.push(sent["id"].as_u64().unwrap());
    }
    let read = |value: &Value| -> Vec<u64> {
        value["messages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|message| message["id"].as_u64().unwrap())
            .collect()
    };
    let newest: Value = app
        .get(format!("/chat/{general}/messages"))
        .acting_as(&admin)
        .await
        .assert_ok()
        .json();
    assert_eq!(read(&newest), ids[20..]);
    assert_eq!(newest["has_older"], true);
    let before = newest["messages"][0]["seq"].as_i64().unwrap();
    let older: Value = app
        .get(format!("/chat/{general}/messages?before={before}"))
        .acting_as(&admin)
        .await
        .assert_ok()
        .json();
    assert_eq!(read(&older), ids[..20]);
    assert_eq!(older["has_older"], false);

    let around: Value = app
        .get(format!("/chat/{general}/messages?around={}", ids[10]))
        .acting_as(&admin)
        .await
        .assert_ok()
        .json();
    assert_eq!(read(&around), ids[..36]);
    let last = around["messages"][35]["seq"].as_i64().unwrap();
    let newer: Value = app
        .get(format!("/chat/{general}/messages?after={last}"))
        .acting_as(&admin)
        .await
        .assert_ok()
        .json();
    assert_eq!(read(&newer), ids[36..]);
    assert_eq!(newer["has_newer"], false);
    assert_eq!(
        (&around["has_older"], &around["has_newer"]),
        (&json!(false), &json!(true))
    );
    let around: Value = app
        .get(format!("/chat/{general}/messages?around={}", ids[65]))
        .acting_as(&admin)
        .await
        .assert_ok()
        .json();
    assert_eq!(read(&around), ids[16..]);
    assert_eq!(
        (&around["has_older"], &around["has_newer"]),
        (&json!(true), &json!(false))
    );
    Ok(())
}

#[laravel::test]
async fn threads_mentions_and_notifications_follow_access(app: Application) -> laravel::Result<()> {
    let _broadcasts = broadcast::fake();
    let (org, admin) = company().await?;
    let an = member(&org, "An", OrgRole::Member).await?;
    let outsider = member(&org, "Outsider", OrgRole::Member).await?;
    let secret = channel(&app, &admin, "plans", true, &[an.id]).await;

    let root = send(&app, &admin, secret, "root", mention(&an, "please look")).await;
    send(&app, &admin, secret, "out", mention(&outsider, "is not here")).await;
    let mentions = Notification::query()
        .filter(Notification::event_type.eq("chat_mentioned"))
        .get()
        .await?;
    assert_eq!(mentions.iter().map(|sent| sent.user_id).collect::<Vec<_>>(), [an.id]);
    assert!(!mentions[0].body.contains("please look"));

    let parent = root["id"].as_u64().unwrap();
    for n in 0..2 {
        app.post(format!("/chat/{secret}/messages"))
            .acting_as(&an)
            .json(json!({ "client_id": format!("r{n}"), "body_json": text("on it"), "parent_id": parent }))
            .await
            .assert_created();
    }
    let replied = Notification::query()
        .filter(Notification::event_type.eq("chat_replied"))
        .get()
        .await?;
    assert_eq!(replied.iter().map(|sent| sent.user_id).collect::<Vec<_>>(), [admin.id]);
    let thread: Value = app
        .get(format!("/chat/messages/{parent}/replies"))
        .acting_as(&an)
        .await
        .assert_ok()
        .json();
    assert_eq!(thread["parent"]["reply_count"], 2);
    assert_eq!(thread["replies"].as_array().unwrap().len(), 2);
    let reply = thread["replies"][0]["id"].as_u64().unwrap();
    app.post(format!("/chat/{secret}/messages"))
        .acting_as(&an)
        .json(json!({ "client_id": "nested", "body_json": text("deeper"), "parent_id": reply }))
        .await
        .assert_status(422);

    // Replies stay out of the main list, and opening the thread clears its notifications.
    let page: Value = app
        .get(format!("/chat/{secret}/messages"))
        .acting_as(&an)
        .await
        .assert_ok()
        .json();
    assert_eq!(page["messages"].as_array().unwrap().len(), 2);
    app.put(format!("/chat/{secret}/read"))
        .acting_as(&admin)
        .json(json!({ "thread_id": parent }))
        .await
        .assert_no_content();
    let unread = Notification::query()
        .filter(Notification::user_id.eq(admin.id) & Notification::read_at.is_null())
        .count()
        .await?;
    assert_eq!(unread, 0);
    Ok(())
}

#[laravel::test]
async fn the_same_people_share_one_direct_conversation(app: Application) -> laravel::Result<()> {
    let _broadcasts = broadcast::fake();
    let (org, admin) = company().await?;
    let an = member(&org, "An", OrgRole::Member).await?;
    let mine: Value = app
        .post("/chat/direct")
        .acting_as(&admin)
        .json(json!({ "user_ids": [an.id] }))
        .await
        .assert_ok()
        .json();
    let theirs: Value = app
        .post("/chat/direct")
        .acting_as(&an)
        .json(json!({ "user_ids": [admin.id] }))
        .await
        .assert_ok()
        .json();
    assert_eq!(mine["id"], theirs["id"]);
    assert_eq!(ChatConversation::query().count().await?, 1);
    app.delete(format!("/chat/{}/members/{}", mine["id"], an.id))
        .acting_as(&an)
        .await
        .assert_status(422);
    Ok(())
}

#[laravel::test]
async fn the_longest_standing_member_runs_a_private_channel_without_owner(app: Application) -> laravel::Result<()> {
    let _broadcasts = broadcast::fake();
    let (org, _) = company().await?;
    let owner = member(&org, "Owner", OrgRole::Member).await?;
    let an = member(&org, "An", OrgRole::Member).await?;
    let binh = member(&org, "Bình", OrgRole::Member).await?;
    let secret = channel(&app, &owner, "handover", true, &[]).await;
    for user in [&an, &binh] {
        app.post(format!("/chat/{secret}/members"))
            .acting_as(&owner)
            .json(json!({ "user_ids": [user.id] }))
            .await
            .assert_no_content();
    }
    let can_manage = async |user: &User| -> bool {
        let details: Value = app
            .get(format!("/chat/{secret}/details"))
            .acting_as(user)
            .await
            .assert_ok()
            .json();
        details["can_manage"].as_bool().unwrap()
    };
    assert!(!can_manage(&an).await);
    OrganizationMember::query()
        .filter(OrganizationMember::user_id.eq(owner.id))
        .delete()
        .await?;
    assert!(can_manage(&an).await);
    assert!(!can_manage(&binh).await);
    app.get(format!("/chat/{secret}/messages"))
        .acting_as(&owner)
        .await
        .assert_not_found();
    Ok(())
}

#[laravel::test]
async fn project_channels_follow_who_can_see_the_project(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let broadcasts = broadcast::fake();
    let (org, admin) = company().await?;
    let an = member(&org, "An", OrgRole::Member).await?;
    let scheme = create!(PermissionScheme {
        organization_id: org.id,
        name: "Nobody",
        is_default: false,
    })
    .await?;
    app.post("/projects")
        .acting_as(&admin)
        .json(json!({ "name": "Website", "key": "WEB", "template": "kanban", "avatar_color": "#0C66E4" }))
        .await;
    let mut project = Project::first_where(Project::key.eq("WEB")).await?.unwrap();
    let path = format!("/projects/{}/chat", project.id);
    app.get(&path).acting_as(&an).await.assert_forbidden();
    let viewers = ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Viewers"))
        .await?
        .unwrap();
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: viewers.id,
        subject_type: SubjectType::User,
        subject_id: an.id,
    })
    .await?;

    let before: Value = app.get(&path).acting_as(&an).await.assert_ok().json();
    assert_eq!(
        (&before["conversation_id"], &before["can_create"]),
        (&Value::Null, &json!(false))
    );
    app.post(&path).acting_as(&an).await.assert_forbidden();
    let made: Value = app.post(&path).acting_as(&admin).await.assert_ok().json();
    let again: Value = app.post(&path).acting_as(&admin).await.assert_ok().json();
    assert_eq!(made, again);
    let id = made["conversation_id"].as_u64().unwrap();
    app.post(format!("/chat/{id}/join"))
        .acting_as(&an)
        .await
        .assert_no_content();
    send(&app, &admin, id, "one", text("kickoff")).await;
    broadcasts.assert_broadcasted_where::<ChatChanged>(|sent| {
        sent.payload["what"] == "sent" && sent.channels.contains(&format!("private-users.{}", an.id))
    });

    update!(project {
        permission_scheme_id: scheme.id
    })
    .await?;
    app.get(format!("/chat/{id}/messages"))
        .acting_as(&an)
        .await
        .assert_not_found();
    let found: Value = app
        .get("/chat/search?q=kickoff")
        .acting_as(&an)
        .await
        .assert_ok()
        .json();
    assert_eq!(found["messages"], json!([]));
    let list: Value = app.get("/chat/conversations").acting_as(&an).await.assert_ok().json();
    assert_eq!(list["conversations"], json!([]));
    let conversation = ChatConversation::find_or_fail(id).await?;
    let audience = compasify_chat::access::audience(&conversation).await?;
    assert!(audience.contains(&admin.id) && !audience.contains(&an.id));

    // Its files go with the project.
    app.post(format!("/chat/{id}/attachments"))
        .acting_as(&admin)
        .attach(
            "file",
            Attachment::from_data(b"plan".as_slice(), "plan.txt").mime("text/plain"),
        )
        .await
        .assert_created();
    let path = ChatAttachment::query().first().await?.unwrap().storage_path;
    disk.assert_exists(&path).await;
    app.delete(format!("/projects/{}", project.id))
        .acting_as(&admin)
        .json(json!({ "confirm_key": "WEB" }))
        .await;
    disk.assert_missing(&path).await;
    Ok(())
}

#[laravel::test]
async fn cards_show_only_what_the_reader_may_see(app: Application) -> laravel::Result<()> {
    let _broadcasts = broadcast::fake();
    let (org, admin) = company().await?;
    let an = member(&org, "An", OrgRole::Member).await?;
    let mut pages = Vec::new();
    for (title, access) in [("Handbook", PageAccess::Public), ("Diary", PageAccess::Private)] {
        let page = create!(Page {
            organization_id: org.id,
            title: title,
            slug: title.to_lowercase(),
            access,
            owned_by_id: admin.id,
            created_by_id: admin.id,
            updated_by_id: admin.id,
        })
        .await?;
        pages.push(page.id);
    }
    let cards: Value = app
        .post("/chat/previews")
        .acting_as(&an)
        .json(json!({ "page_ids": pages, "issue_keys": ["NOPE-1"] }))
        .await
        .assert_ok()
        .json();
    assert_eq!(cards["issues"], json!([]));
    assert!(!cards["pages"].to_string().contains("Diary"));
    let cards: Value = app
        .post("/chat/previews")
        .acting_as(&admin)
        .json(json!({ "page_ids": pages }))
        .await
        .assert_ok()
        .json();
    assert_eq!(cards["pages"].as_array().unwrap().len(), 2);
    Ok(())
}

#[laravel::test]
async fn search_ignores_vietnamese_accents_and_wildcards(app: Application) -> laravel::Result<()> {
    let _broadcasts = broadcast::fake();
    let (_, admin) = company().await?;
    let general = channel(&app, &admin, "general", false, &[]).await;
    let message = send(&app, &admin, general, "one", text("Đã duyệt ngân sách quý 3")).await;
    send(&app, &admin, general, "two", text("another thing")).await;
    for (query, found) in [
        ("ngan%20sach%20da", true),
        ("ngân%20sách", true),
        ("%25", false),
        ("ngan%20thing", false),
    ] {
        let result: Value = app
            .get(format!("/chat/search?q={query}"))
            .acting_as(&admin)
            .await
            .assert_ok()
            .json();
        let ids: Vec<&Value> = result["messages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|hit| &hit["id"])
            .collect();
        assert_eq!(ids, if found { vec![&message["id"]] } else { vec![] }, "{query}");
    }
    Ok(())
}

#[laravel::test]
async fn spaces_around_formatting_and_mentions_are_kept(app: Application) -> laravel::Result<()> {
    let _broadcasts = broadcast::fake();
    let (org, admin) = company().await?;
    let an = member(&org, "An", OrgRole::Member).await?;
    let general = channel(&app, &admin, "general", false, &[an.id]).await;
    let written = json!({ "type": "doc", "content": [
        { "type": "paragraph", "content": [
            { "type": "text", "text": "Hi " },
            { "type": "mention", "attrs": { "id": format!("user:{}", an.id), "label": "An" } },
            { "type": "text", "text": " please " },
            { "type": "text", "text": "check", "marks": [{ "type": "bold" }] },
            { "type": "text", "text": " " },
            { "type": "text", "text": "now", "marks": [{ "type": "italic" }] }
        ] },
        { "type": "codeBlock", "content": [{ "type": "text", "text": "    indented" }] }
    ] });
    let sent = send(&app, &admin, general, "spaces", written.clone()).await;
    let texts = |body: &Value| -> Vec<String> {
        body["content"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|block| block["content"].as_array().unwrap())
            .filter_map(|node| node["text"].as_str().map(str::to_owned))
            .collect()
    };
    assert_eq!(texts(&sent["body"]), texts(&written));
    let edited: Value = app
        .patch(format!("/chat/messages/{}", sent["id"]))
        .acting_as(&admin)
        .json(json!({ "body_json": written }))
        .await
        .assert_ok()
        .json();
    assert_eq!(texts(&edited["message"]["body"]), texts(&written));
    Ok(())
}

#[laravel::test]
async fn removing_someone_who_was_never_there_tells_them_nothing(app: Application) -> laravel::Result<()> {
    let broadcasts = broadcast::fake();
    let (org, admin) = company().await?;
    let an = member(&org, "An", OrgRole::Member).await?;
    let outsider = member(&org, "Outsider", OrgRole::Member).await?;
    let secret = channel(&app, &admin, "plans", true, &[an.id]).await;
    for person in [&outsider, &an] {
        app.delete(format!("/chat/{secret}/members/{}", person.id))
            .acting_as(&admin)
            .await
            .assert_no_content();
    }
    let sent = broadcasts.broadcast_named("ChatChanged");
    let reached = |user: u64| {
        let name = format!("private-users.{user}");
        sent.iter().any(|sent| sent.channels.contains(&name))
    };
    assert!(reached(an.id) && !reached(outsider.id));
    Ok(())
}

#[laravel::test]
async fn someone_who_left_still_names_a_direct_conversation(app: Application) -> laravel::Result<()> {
    let _broadcasts = broadcast::fake();
    let (org, admin) = company().await?;
    let mut an = member(&org, "An", OrgRole::Member).await?;
    let direct: Value = app
        .post("/chat/direct")
        .acting_as(&admin)
        .json(json!({ "user_ids": [an.id] }))
        .await
        .assert_ok()
        .json();
    update!(an {
        suspended_at: Some(laravel::now())
    })
    .await?;
    let details: Value = app
        .get(format!("/chat/{}/details", direct["id"]))
        .acting_as(&admin)
        .await
        .assert_ok()
        .json();
    let members: Vec<_> = details["members"]
        .as_array()
        .unwrap()
        .iter()
        .map(|person| (person["name"].as_str().unwrap(), person["is_active"].as_bool().unwrap()))
        .collect();
    assert_eq!(members, [("Admin", true), ("An", false)]);
    Ok(())
}
