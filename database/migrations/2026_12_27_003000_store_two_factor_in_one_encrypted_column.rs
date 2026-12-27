use laravel::db::Transaction;

/// Laravel keeps the authenticator secret and recovery codes together. Existing recovery codes are
/// hashed and can't move over, so people who had two-factor authentication on set it up again.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            table.drop_column("two_factor_secret");
            table.drop_column("two_factor_confirmed_at");
            table.drop_column("two_factor_recovery_codes");
            table.text("two_factor").nullable();
        })
        .await
}
