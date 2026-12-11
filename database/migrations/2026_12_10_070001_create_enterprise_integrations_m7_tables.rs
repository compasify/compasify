use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("confluence_instances", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.string("name").length(120);
            table.string("base_url").length(500);
            table.string("auth_mode").length(24).default("pat");
            table.string("username").length(255).nullable();
            table.text("token_ciphertext").nullable();
            table.text("custom_ca_pem").nullable();
            table.boolean("allow_insecure_tls").default(false);
            table.jsonb("ssrf_allowlist").default("[]");
            table.boolean("is_active").default(true);
            table.timestamp("last_tested_at").nullable();
            table.string("last_status").length(24).nullable();
            table.timestamps();

            table.index(["organization_id", "is_active"]);
        })
        .await?;

    tx.schema()
        .create("confluence_space_mappings", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.foreign_id("project_id").constrained().cascade_on_delete();
            table.foreign_id("confluence_instance_id").constrained().cascade_on_delete();
            table.string("space_key").length(64);
            table.string("space_name").length(255).nullable();
            table.boolean("auto_link_enabled").default(true);
            table.timestamps();

            table.unique(["project_id", "confluence_instance_id", "space_key"]);
        })
        .await?;

    tx.schema()
        .create("issue_confluence_links", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.foreign_id("issue_id").constrained().cascade_on_delete();
            table.foreign_id("confluence_instance_id").constrained().cascade_on_delete();
            table.string("page_id").length(64);
            table.string("space_key").length(64);
            table.string("title").length(500);
            table.string("page_url").length(1000);
            table.text("excerpt").nullable();
            table.timestamp("last_synced_at").nullable();
            table.foreign_id("created_by").nullable().references("users").null_on_delete();
            table.timestamps();

            table.unique(["issue_id", "confluence_instance_id", "page_id"]);
            table.index(["organization_id", "issue_id"]);
        })
        .await?;

    tx.schema()
        .create("confluence_import_batches", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.foreign_id("project_id").constrained().cascade_on_delete();
            table.foreign_id("confluence_instance_id").constrained().cascade_on_delete();
            table.string("space_key").length(64);
            table.foreign_id("started_by").references("users");
            table.string("status").length(24).default("completed");
            table.integer("pages_imported").default(0);
            table.text("error_message").nullable();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("imported_doc_drafts", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.foreign_id("project_id").constrained().cascade_on_delete();
            table
                .foreign_id("batch_id")
                .references("confluence_import_batches")
                .cascade_on_delete();
            table.string("external_page_id").length(64);
            table.string("parent_external_id").length(64).nullable();
            table.string("title").length(500);
            table.string("source_url").length(1000);
            table.jsonb("content_json");
            table.text("content_html");
            table.text("content_markdown");
            table.text("content_stripped");
            table.foreign_id("created_by").references("users");
            table.timestamps();

            table.index(["project_id", "batch_id"]);
        })
        .await?;

    tx.schema()
        .create("gitlab_instances", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.string("name").length(120);
            table.string("base_url").length(500);
            table.string("auth_mode").length(16).default("pat");
            table.text("token_ciphertext").nullable();
            table.text("webhook_secret_ciphertext").nullable();
            table.string("oauth_client_id").length(255).nullable();
            table.text("oauth_client_secret_ciphertext").nullable();
            table.text("oauth_access_token_ciphertext").nullable();
            table.text("oauth_refresh_token_ciphertext").nullable();
            table.timestamp("oauth_expires_at").nullable();
            table.text("custom_ca_pem").nullable();
            table.boolean("allow_insecure_tls").default(false);
            table.jsonb("ssrf_allowlist").default("[]");
            table.boolean("is_active").default(true);
            table.timestamp("last_tested_at").nullable();
            table.string("last_status").length(24).nullable();
            table.timestamps();

            table.index(["organization_id", "is_active"]);
        })
        .await?;

    tx.schema()
        .create("gitlab_repo_mappings", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.foreign_id("project_id").constrained().cascade_on_delete();
            table
                .foreign_id("gitlab_instance_id")
                .references("gitlab_instances")
                .cascade_on_delete();
            table.string("gitlab_project_id").length(64);
            table.string("path_with_namespace").length(255);
            table.string("default_branch").length(120).default("main");
            table.string("web_url").length(1000);
            table.big_integer("remote_webhook_id").nullable();
            table
                .foreign_id("dev_integration_id")
                .nullable()
                .references("dev_integrations")
                .null_on_delete();
            table.boolean("smart_commits_enabled").default(true);
            table.boolean("bidirectional_issue_sync").default(false);
            table.timestamps();

            table.unique(["project_id", "gitlab_instance_id", "gitlab_project_id"]);
        })
        .await?;

    tx.schema()
        .create("gitlab_issue_sync_links", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table
                .foreign_id("gitlab_repo_mapping_id")
                .references("gitlab_repo_mappings")
                .cascade_on_delete();
            table.foreign_id("issue_id").references("issues").cascade_on_delete();
            table.big_integer("gitlab_issue_id");
            table.big_integer("gitlab_issue_iid");
            table.string("gitlab_web_url").length(1000);
            table.string("last_sync_origin").length(16);
            table.string("last_synced_hash").length(64);
            table.timestamp("last_synced_at");
            table.timestamps();

            table.unique(["gitlab_repo_mapping_id", "gitlab_issue_iid"]);
            table.unique(["gitlab_repo_mapping_id", "issue_id"]);
        })
        .await?;

    tx.schema()
        .create("dev_pipelines", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.foreign_id("project_id").constrained().cascade_on_delete();
            table.foreign_id("issue_id").nullable().references("issues").null_on_delete();
            table.string("provider").length(32);
            table.string("external_id").length(120);
            table.string("repo_name").length(255);
            table.string("git_ref").length(255);
            table.string("commit_sha").length(64).nullable();
            table.string("status").length(32);
            table.string("web_url").length(1000);
            table.integer("duration_secs").nullable();
            table.jsonb("jobs_json").default("[]");
            table.timestamp("occurred_at");
            table.timestamps();

            table.unique(["project_id", "provider", "external_id"]);
            table.index(["issue_id", "occurred_at"]);
        })
        .await?;

    tx.schema()
        .create("dev_deployments", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.foreign_id("project_id").constrained().cascade_on_delete();
            table.foreign_id("issue_id").nullable().references("issues").null_on_delete();
            table.string("provider").length(32);
            table.string("external_id").length(120);
            table.string("repo_name").length(255);
            table.string("environment_name").length(120);
            table.string("git_ref").length(255);
            table.string("commit_sha").length(64).nullable();
            table.string("status").length(32);
            table.string("web_url").length(1000).nullable();
            table.string("actor_name").length(120).nullable();
            table.timestamp("occurred_at");
            table.timestamps();

            table.unique(["project_id", "provider", "external_id"]);
            table.index(["project_id", "environment_name", "occurred_at"]);
        })
        .await?;

    tx.schema()
        .create("ci_alert_receivers", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.foreign_id("project_id").constrained().cascade_on_delete();
            table.string("kind").length(16);
            table.string("provider").length(32);
            table.string("name").length(120);
            table.string("endpoint_token").length(64).unique();
            table.text("secret_ciphertext").nullable();
            table.big_integer("default_issue_type_id").nullable();
            table.big_integer("default_priority_id").nullable();
            table.boolean("is_active").default(true);
            table.timestamps();

            table.index(["organization_id", "project_id", "is_active"]);
        })
        .await?;

    tx.schema()
        .create("alert_incidents", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.foreign_id("project_id").constrained().cascade_on_delete();
            table
                .foreign_id("receiver_id")
                .references("ci_alert_receivers")
                .cascade_on_delete();
            table.foreign_id("issue_id").nullable().references("issues").null_on_delete();
            table.string("provider").length(32);
            table.string("fingerprint").length(128);
            table.string("severity").length(24);
            table.string("status").length(24);
            table.string("title").length(500);
            table.string("external_url").length(1000).nullable();
            table.integer("occurrence_count").default(1);
            table.timestamp("first_seen_at");
            table.timestamp("last_seen_at");
            table.timestamp("resolved_at").nullable();
            table.jsonb("last_payload").default("{}");
            table.timestamps();

            table.unique(["project_id", "provider", "fingerprint"]);
        })
        .await?;

    tx.schema()
        .create("chat_connections", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.string("platform").length(24);
            table.string("name").length(120);
            table.string("api_base_url").length(500).nullable();
            table.text("webhook_url_ciphertext").nullable();
            table.text("bot_token_ciphertext").nullable();
            table.text("signing_secret_ciphertext").nullable();
            table.string("public_key_hex").length(128).nullable();
            table.jsonb("ssrf_allowlist").default("[]");
            table.text("custom_ca_pem").nullable();
            table.boolean("allow_insecure_tls").default(false);
            table.boolean("is_active").default(true);
            table.timestamps();

            table.index(["organization_id", "platform", "is_active"]);
        })
        .await?;

    tx.schema()
        .create("chat_project_channels", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.foreign_id("project_id").constrained().cascade_on_delete();
            table
                .foreign_id("chat_connection_id")
                .references("chat_connections")
                .cascade_on_delete();
            table.string("channel_id").length(120);
            table.string("channel_name").length(120);
            table
                .jsonb("notify_events")
                .default(r#"["issue_created","issue_transitioned","issue_commented","alert_fired"]"#);
            table.boolean("is_active").default(true);
            table.timestamps();

            table.unique(["project_id", "chat_connection_id", "channel_id"]);
        })
        .await?;

    tx.schema()
        .create("chat_user_links", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table
                .foreign_id("chat_connection_id")
                .references("chat_connections")
                .cascade_on_delete();
            table.string("provider").length(24);
            table.string("external_workspace_id").length(128).default("");
            table.string("external_user_id").length(128);
            table.foreign_id("user_id").references("users").cascade_on_delete();
            table.timestamp("verified_at");
            table.timestamps();

            table.unique([
                "organization_id",
                "provider",
                "external_workspace_id",
                "external_user_id",
            ]);
            table.index(["organization_id", "user_id"]);
        })
        .await?;

    tx.schema()
        .create("mail_ingest_configs", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.foreign_id("project_id").constrained().cascade_on_delete();
            table.string("name").length(120);
            table.string("ingest_address").length(255);
            table.string("mode").length(16);
            table.string("imap_host").length(255).nullable();
            table.integer("imap_port").default(993);
            table.string("imap_tls_mode").length(16).default("implicit_tls");
            table.string("imap_username").length(255).nullable();
            table.text("imap_password_ciphertext").nullable();
            table.string("imap_mailbox").length(120).default("INBOX");
            table.text("custom_ca_pem").nullable();
            table.boolean("allow_insecure_tls").default(false);
            table.jsonb("ssrf_allowlist").default("[]");
            table.string("webhook_token").length(64).unique();
            table.text("webhook_secret_ciphertext").nullable();
            table.big_integer("default_issue_type_id").nullable();
            table.string("poll_cron").length(64).default("*/5 * * * *");
            table.timestamp("last_polled_at").nullable();
            table.string("last_poll_status").length(24).nullable();
            table.text("last_poll_error").nullable();
            table.boolean("is_active").default(true);
            table.timestamps();

            table.index(["organization_id", "is_active"]);
        })
        .await?;

    tx.schema()
        .create("email_message_threads", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.foreign_id("issue_id").references("issues").cascade_on_delete();
            table.string("message_id").length(500);
            table.string("subject").length(500).nullable();
            table.string("sender_email").length(255).nullable();
            table.timestamp("created_at");

            table.unique(["organization_id", "message_id"]);
            table.index(["issue_id"]);
        })
        .await
}
