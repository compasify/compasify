use laravel::event::Event;

#[derive(Clone, Debug, Event)]
#[event(broadcast(private = "users.{user_id}"))]
pub struct UserNotificationCreated {
    pub user_id: u64,
    pub notification_id: u64,
    pub issue_id: Option<u64>,
    pub event_type: String,
    pub title: String,
    pub body: String,
    pub url: String,
    pub unread_count: i64,
}
