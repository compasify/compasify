//! Web routes owned by this crate. Registering them here compiles their handlers with the crate,
//! in parallel with the others, instead of all together in the application crate.

use laravel::http::middleware::Throttle;
use laravel::prelude::*;

use crate::http::handlers::{attachments, conversations, members, messages, previews, project_channels, search};

/// Mount inside the group that blocks guests.
pub fn workspace(route: &mut Router) {
    route.get("/chat", conversations::index);
    route.get("/chat/conversations", conversations::list);
    route.get("/chat/channels", conversations::channels);
    route.post("/chat/channels", conversations::store_channel);
    route.post("/chat/direct", conversations::store_direct);
    route.get("/chat/people", members::search);
    route.get("/chat/search", search::index);
    route.post("/chat/previews", previews::store);

    route.get("/chat/attachments/{chat_attachment}", attachments::show);
    route.get("/chat/messages/{chat_message}/replies", messages::replies);
    route.patch("/chat/messages/{chat_message}", messages::update);
    route.delete("/chat/messages/{chat_message}", messages::destroy);
    route.put("/chat/messages/{chat_message}/reactions", messages::react);
    route.put("/chat/messages/{chat_message}/pin", messages::pin);
    route.post("/chat/messages/{chat_message}/issues", messages::link_issue);

    route.get("/chat/{chat_conversation}", conversations::show);
    route.get("/chat/{chat_conversation}/details", conversations::details);
    route.patch("/chat/{chat_conversation}", conversations::update);
    route.get("/chat/{chat_conversation}/messages", messages::index);
    route
        .post("/chat/{chat_conversation}/messages", messages::store)
        .middleware(Throttle::per_minute(120).bucket("chat-messages"));
    route.get("/chat/{chat_conversation}/changes", messages::changes);
    route.get("/chat/{chat_conversation}/pins", messages::pins);
    route.put("/chat/{chat_conversation}/read", messages::read);
    route
        .post("/chat/{chat_conversation}/attachments", attachments::store)
        .middleware(Throttle::per_minute(60).bucket("chat-attachments"));
    route.post("/chat/{chat_conversation}/join", members::join);
    route.patch("/chat/{chat_conversation}/membership", members::update);
    route.post("/chat/{chat_conversation}/members", members::store);
    route.delete("/chat/{chat_conversation}/members/{user}", members::destroy);

    route.get("/projects/{project}/chat", project_channels::show);
    route.post("/projects/{project}/chat", project_channels::store);
}
