use laravel::prelude::*;

use crate::http::handlers::dev_mailbox;

pub fn routes(route: &mut Router) {
    route.get("/_dev/mailbox", dev_mailbox::index);
    route.delete("/_dev/mailbox", dev_mailbox::clear);
}
