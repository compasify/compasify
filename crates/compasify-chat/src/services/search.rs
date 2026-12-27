use compasify_core::models::User;
use laravel::db;

use crate::models::ChatMessage;
use crate::services::conversations;

const LIMIT: i64 = 50;
const MAX_WORDS: usize = 5;

/// Messages holding every word, newest first, with or without Vietnamese accents. Looks only where
/// the person can read: conversations they are in, public channels, and channels of their projects.
pub async fn messages(
    user: &User,
    organization_id: u64,
    text: &str,
    within: Option<u64>,
) -> laravel::Result<Vec<ChatMessage>> {
    let mut words: Vec<String> = text
        .split_whitespace()
        .take(MAX_WORDS)
        .map(|word| {
            let word = word.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
            format!("%{word}%")
        })
        .collect();
    if words.is_empty() {
        return Ok(Vec::new());
    }
    // Unused places hold "%", which the database skips instead of matching it against every message.
    words.resize(MAX_WORDS, "%".to_owned());

    let mut places: Vec<i64> = conversations::readable_ids(user, organization_id).await?;
    if let Some(within) = within {
        places.retain(|id| *id == within as i64);
    }
    if places.is_empty() {
        return Ok(Vec::new());
    }

    let [a, b, c, d, e] = &words[..] else {
        return Ok(Vec::new());
    };
    let ids = db::query!(
        "SELECT id FROM chat_messages
         WHERE conversation_id IN ({...places}) AND deleted_at IS NULL
           AND search_text LIKE compasify_search_fold({a}::text)
           AND ({b}::text = '%' OR search_text LIKE compasify_search_fold({b}::text))
           AND ({c}::text = '%' OR search_text LIKE compasify_search_fold({c}::text))
           AND ({d}::text = '%' OR search_text LIKE compasify_search_fold({d}::text))
           AND ({e}::text = '%' OR search_text LIKE compasify_search_fold({e}::text))
         ORDER BY id DESC LIMIT {LIMIT}"
    )
    .select_as::<i64>()
    .await?;
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    ChatMessage::query()
        .filter(ChatMessage::id.is_in(ids.into_iter().map(|id| id as u64).collect::<Vec<_>>()))
        .order_by(ChatMessage::id.desc())
        .get()
        .await
}
