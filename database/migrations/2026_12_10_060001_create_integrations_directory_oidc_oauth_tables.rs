use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            table.string("auth_source").length(16).default("local");
            table.boolean("is_super_admin").default(false);
        })
        .await?;

    tx.query(
        "UPDATE users
         SET is_super_admin = TRUE
         WHERE id IN (
             SELECT DISTINCT user_id
             FROM organization_members
             WHERE role = 'owner'
         )",
    )
    .statement()
    .await?;

    tx.schema()
        .create("plugin_installations", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table
                .foreign_id("project_id")
                .nullable()
                .constrained()
                .cascade_on_delete();
            table.string("plugin_id").length(64);
            table.string("display_name").length(120);
            table.string("category").length(32);
            table.boolean("enabled").default(true);
            table.jsonb("config_json").default("{}");
            table.text("secrets_ciphertext").nullable();
            table.jsonb("ssrf_allowlist").default("[]");
            table.text("custom_ca_pem").nullable();
            table.boolean("allow_insecure_tls").default(false);
            table.string("health_status").length(24).default("unknown");
            table.text("health_message").nullable();
            table.timestamp("last_health_at").nullable();
            table.timestamps();
        })
        .await?;

    tx.query(
        "CREATE UNIQUE INDEX uq_plugin_install_org
         ON plugin_installations (organization_id, plugin_id)
         WHERE project_id IS NULL",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE UNIQUE INDEX uq_plugin_install_proj
         ON plugin_installations (organization_id, project_id, plugin_id)
         WHERE project_id IS NOT NULL",
    )
    .statement()
    .await?;

    tx.schema()
        .create("plugin_sync_logs", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table
                .foreign_id("plugin_installation_id")
                .nullable()
                .constrained()
                .null_on_delete();
            table.big_integer("directory_config_id").nullable();
            table.string("plugin_id").length(64);
            table.string("trigger_mode").length(24);
            table.string("status").length(24);
            table.integer("users_scanned").default(0);
            table.integer("users_created").default(0);
            table.integer("users_updated").default(0);
            table.integer("users_suspended").default(0);
            table.integer("groups_synced").default(0);
            table.jsonb("summary_json").default("{}");
            table.text("error_message").nullable();
            table.timestamp("started_at");
            table.timestamp("finished_at").nullable();

            table.index(["organization_id", "started_at"]);
        })
        .await?;

    tx.schema()
        .create("integration_delivery_logs", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table
                .foreign_id("plugin_installation_id")
                .nullable()
                .constrained()
                .null_on_delete();
            table.string("plugin_id").length(64);
            table.string("direction").length(16);
            table.string("event_name").length(96);
            table.string("target_url").length(1000).nullable();
            table.integer("status_code").nullable();
            table.integer("duration_ms").nullable();
            table.jsonb("payload_excerpt").default("{}");
            table.text("error_message").nullable();
            table.timestamp("created_at");

            table.index(["organization_id", "created_at"]);
        })
        .await?;

    tx.schema()
        .create("directory_configs", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.string("name").length(120);
            table.string("provider_type").length(32).default("ldap");
            table.string("ldap_url").length(500);
            table.string("tls_mode").length(16).default("starttls");
            table.text("custom_ca_pem").nullable();
            table.boolean("allow_insecure_tls").default(false);
            table.jsonb("ssrf_allowlist").default("[]");
            table.string("bind_dn").length(500).default("");
            table.text("bind_password_ciphertext").nullable();
            table.string("base_dn").length(500);
            table.string("user_search_base").length(500).nullable();
            table.string("user_filter").length(500);
            table.string("group_search_base").length(500).nullable();
            table.string("group_filter").length(500);
            table.string("directory_flavor").length(32).default("generic");
            table.integer("page_size").default(500);
            table.jsonb("attribute_map").default("{}");
            table.jsonb("group_mapping").default("{}");
            table.string("sync_cron").length(64).default("0 * * * *");
            table.boolean("auto_provision").default(true);
            table.boolean("auto_suspend").default(true);
            table.boolean("is_active").default(true);
            table.timestamp("last_synced_at").nullable();
            table.string("last_sync_status").length(24).nullable();
            table.timestamps();

            table.index(["organization_id", "is_active"]);
        })
        .await?;

    tx.schema()
        .create("external_identities", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("provider_type").length(16);
            table.string("provider_key").length(120);
            table.string("external_subject").length(500);
            table.string("external_username").length(255).nullable();
            table.jsonb("raw_attributes").default("{}");
            table.boolean("suspended_by_directory").default(false);
            table.timestamp("last_synced_at").nullable();
            table.timestamps();

            table.unique(["provider_type", "provider_key", "external_subject"]);
            table.index(["organization_id", "user_id"]);
        })
        .await?;

    tx.schema()
        .create("oidc_providers", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.string("name").length(120);
            table.string("slug").length(64).unique();
            table.string("provider_preset").length(32).default("generic");
            table.string("issuer_url").length(500);
            table.string("discovery_url").length(500);
            table.string("client_id").length(255);
            table.text("client_secret_ciphertext").nullable();
            table.text("custom_ca_pem").nullable();
            table.boolean("allow_insecure_tls").default(false);
            table.jsonb("ssrf_allowlist").default("[]");
            table
                .jsonb("scopes")
                .default(r#"["openid","profile","email","groups"]"#);
            table.string("group_claim").length(64).default("groups");
            table.jsonb("group_mapping").default("{}");
            table.boolean("auto_provision").default(true);
            table.boolean("is_active").default(true);
            table.timestamps();

            table.index(["organization_id", "is_active"]);
        })
        .await?;

    tx.schema()
        .create("oauth_apps", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.foreign_id("created_by").references("users");
            table.string("name").length(120);
            table.text("description").nullable();
            table.string("client_id").length(80).unique();
            table.string("client_secret_hash").length(128);
            table.jsonb("redirect_uris").default("[]");
            table.jsonb("allowed_scopes").default("[]");
            table.boolean("is_confidential").default(true);
            table.boolean("is_active").default(true);
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("oauth_authorization_codes", |table| {
            table.id();
            table.foreign_id("oauth_app_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("code_hash").length(64).unique();
            table.string("redirect_uri").length(1000);
            table.jsonb("scopes").default("[]");
            table.string("code_challenge").length(128).nullable();
            table.string("code_challenge_method").length(16).nullable();
            table.timestamp("expires_at");
            table.timestamp("used_at").nullable();
            table.timestamp("created_at");
        })
        .await?;

    tx.schema()
        .create("oauth_access_tokens", |table| {
            table.id();
            table.foreign_id("oauth_app_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("access_token_hash").length(64).unique();
            table.string("refresh_token_hash").length(64).nullable().unique();
            table.jsonb("scopes").default("[]");
            table.timestamp("expires_at");
            table.timestamp("refresh_expires_at").nullable();
            table.timestamp("revoked_at").nullable();
            table.timestamp("last_used_at").nullable();
            table.timestamps();
        })
        .await
}
