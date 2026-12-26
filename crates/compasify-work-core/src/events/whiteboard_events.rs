use laravel::event::Event;

/// Something on a whiteboard changed. It carries no content, because what a person may see of the board
/// differs; browsers load it again.
#[derive(Clone, Debug, Event)]
#[event(broadcast(private = "whiteboard-rooms.{room_id}"))]
pub struct WhiteboardChanged {
    pub room_id: u64,
    /// The stored version of the items, or none when only the comments, votes or timer changed.
    pub version: Option<i32>,
}
