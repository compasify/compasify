use laravel::db::Transaction;

/// Folds text the way `page_search::fold_vietnamese_ascii` does, including `đ`, without needing `unaccent`.
const CREATE_FOLD_FUNCTION: &str = "
    CREATE OR REPLACE FUNCTION compasify_search_fold(value text) RETURNS text
    LANGUAGE sql IMMUTABLE PARALLEL SAFE AS $$
        SELECT lower(translate(
            normalize(value, NFC),
            'àáạảãâầấậẩẫăằắặẳẵäåāÀÁẠẢÃÂẦẤẬẨẪĂẰẮẶẲẴÄÅĀèéẹẻẽêềếệểễëēÈÉẸẺẼÊỀẾỆỂỄËĒìíịỉĩîïīÌÍỊỈĨÎÏĪòóọỏõôồốộổỗơờớợởỡöøōÒÓỌỎÕÔỒỐỘỔỖƠỜỚỢỞỠÖØŌùúụủũưừứựửữûüūÙÚỤỦŨƯỪỨỰỬỮÛÜŪỳýỵỷỹÿỲÝỴỶỸŸđĐçÇñÑ',
            'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaeeeeeeeeeeeeeeeeeeeeeeeeeeiiiiiiiiiiiiiiiioooooooooooooooooooooooooooooooooooooooouuuuuuuuuuuuuuuuuuuuuuuuuuuuyyyyyyyyyyyyddccnn'
        ))
    $$";

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for statement in [
        CREATE_FOLD_FUNCTION,
        "CREATE INDEX IF NOT EXISTS issues_organization_issue_number_idx ON issues (organization_id, issue_number)",
        // Without pg_trgm search still finds the same issues, only slower on large projects.
        "DO $$
         BEGIN
             BEGIN
                 CREATE EXTENSION IF NOT EXISTS pg_trgm;
             EXCEPTION
                 WHEN insufficient_privilege OR undefined_file OR feature_not_supported THEN
                     NULL;
             END;

             IF EXISTS (SELECT 1 FROM pg_extension WHERE extname = 'pg_trgm') THEN
                 CREATE INDEX IF NOT EXISTS issues_summary_fold_trgm_idx
                     ON issues USING gin (compasify_search_fold(summary) gin_trgm_ops);
                 CREATE INDEX IF NOT EXISTS issues_key_trgm_idx
                     ON issues USING gin (key gin_trgm_ops);
             END IF;
         END $$",
    ] {
        tx.query(statement).statement().await?;
    }

    Ok(())
}
