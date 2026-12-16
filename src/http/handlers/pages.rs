pub use compasify_docs::http::handlers::pages::*;

pub use crate::bridges::docs_confluence::{
    PromoteDraftInput, promote_confluence_batch_handler as promote_confluence_batch,
    promote_confluence_draft_handler as promote_confluence_draft,
};
