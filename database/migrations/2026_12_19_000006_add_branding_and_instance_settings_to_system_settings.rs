use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "ALTER TABLE system_settings
         ADD COLUMN IF NOT EXISTS app_name TEXT,
         ADD COLUMN IF NOT EXISTS app_tagline TEXT,
         ADD COLUMN IF NOT EXISTS logo_light_path TEXT,
         ADD COLUMN IF NOT EXISTS logo_dark_path TEXT,
         ADD COLUMN IF NOT EXISTS logo_mark_path TEXT,
         ADD COLUMN IF NOT EXISTS favicon_path TEXT,
         ADD COLUMN IF NOT EXISTS brand_accent_color VARCHAR(16),
         ADD COLUMN IF NOT EXISTS login_welcome_message TEXT,
         ADD COLUMN IF NOT EXISTS show_powered_by BOOLEAN NOT NULL DEFAULT TRUE,
         ADD COLUMN IF NOT EXISTS default_locale VARCHAR(10) NOT NULL DEFAULT 'en',
         ADD COLUMN IF NOT EXISTS default_theme VARCHAR(16) NOT NULL DEFAULT 'system',
         ADD COLUMN IF NOT EXISTS default_ui_density VARCHAR(16) NOT NULL DEFAULT 'comfortable',
         ADD COLUMN IF NOT EXISTS default_timezone VARCHAR(64) NOT NULL DEFAULT 'UTC',
         ADD COLUMN IF NOT EXISTS default_week_start VARCHAR(16) NOT NULL DEFAULT 'monday',
         ADD COLUMN IF NOT EXISTS announcement_enabled BOOLEAN NOT NULL DEFAULT FALSE,
         ADD COLUMN IF NOT EXISTS announcement_level VARCHAR(16) NOT NULL DEFAULT 'info',
         ADD COLUMN IF NOT EXISTS announcement_message TEXT,
         ADD COLUMN IF NOT EXISTS announcement_link_url TEXT,
         ADD COLUMN IF NOT EXISTS announcement_link_label VARCHAR(120),
         ADD COLUMN IF NOT EXISTS announcement_dismissible BOOLEAN NOT NULL DEFAULT TRUE,
         ADD COLUMN IF NOT EXISTS guides_url TEXT,
         ADD COLUMN IF NOT EXISTS support_url TEXT,
         ADD COLUMN IF NOT EXISTS support_email VARCHAR(255),
         ADD COLUMN IF NOT EXISTS terms_url TEXT,
         ADD COLUMN IF NOT EXISTS privacy_url TEXT,
         ADD COLUMN IF NOT EXISTS allow_public_registration BOOLEAN NOT NULL DEFAULT TRUE,
         ADD COLUMN IF NOT EXISTS allowed_signup_domains JSONB NOT NULL DEFAULT '[]'::jsonb,
         ADD COLUMN IF NOT EXISTS allow_password_login BOOLEAN NOT NULL DEFAULT TRUE,
         ADD COLUMN IF NOT EXISTS maintenance_mode BOOLEAN NOT NULL DEFAULT FALSE,
         ADD COLUMN IF NOT EXISTS maintenance_message TEXT,
         ADD COLUMN IF NOT EXISTS mail_driver VARCHAR(32) NOT NULL DEFAULT 'env',
         ADD COLUMN IF NOT EXISTS mail_from_address VARCHAR(255),
         ADD COLUMN IF NOT EXISTS mail_from_name VARCHAR(255),
         ADD COLUMN IF NOT EXISTS mail_resend_api_key_encrypted TEXT,
         ADD COLUMN IF NOT EXISTS mail_smtp_host VARCHAR(255),
         ADD COLUMN IF NOT EXISTS mail_smtp_port INTEGER NOT NULL DEFAULT 587,
         ADD COLUMN IF NOT EXISTS mail_smtp_username VARCHAR(255),
         ADD COLUMN IF NOT EXISTS mail_smtp_password_encrypted TEXT,
         ADD COLUMN IF NOT EXISTS mail_smtp_encryption VARCHAR(16) NOT NULL DEFAULT 'starttls'",
    )
    .statement()
    .await?;

    Ok(())
}
