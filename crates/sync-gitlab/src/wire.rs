//! Match only the fields explicitly requested by the three fixed query documents.
//! A missing nullable field must not be mistaken for an explicit null (e.g. parent).

use integration_sync::Timestamp;
use serde::de::IgnoredAny;
use serde::{Deserialize, Deserializer};

use crate::{Failure, Result};

fn nullable<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> std::result::Result<Option<T>, D::Error> {
    Option::deserialize(d)
}

macro_rules! wire {
    ($name:ident $(<$t:ident>)? { $($(#[$attr:meta])* $field:ident: $ty:ty),* $(,)? }) => {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        pub(crate) struct $name $(<$t>)? {
            $($(#[$attr])* pub $field: $ty),*
        }
    };
}

wire!(Envelope<T> { data: Data<T>, #[serde(default)] errors: Vec<IgnoredAny> });
wire!(Data<T> { #[serde(deserialize_with = "nullable")] current_user: Option<Id>, row: T });
wire!(Id { id: String });
wire!(Permissions { read: bool });
wire!(PageInfo {
    has_next_page: bool,
    has_previous_page: bool
});
wire!(Connection<T> { page_info: PageInfo, count: usize, nodes: Vec<T> });

impl PageInfo {
    fn complete(&self) -> Result<()> {
        if self.has_next_page || self.has_previous_page {
            Err(Failure::Limit)
        } else {
            Ok(())
        }
    }
}

impl<T> Connection<T> {
    pub fn complete(self, limit: usize) -> Result<Vec<T>> {
        self.page_info.complete()?;
        if self.count != self.nodes.len() {
            return Err(Failure::Unstable);
        }
        if self.count > limit {
            return Err(Failure::Limit);
        }
        Ok(self.nodes)
    }
}

wire!(Access { string_value: String });
wire!(Inventory {
    id: String, full_path: String, visibility: String, user_permissions: Permissions,
    group: Option<Id>, issues_enabled: Option<bool>, issues_access_level: Option<Access>,
    work_items: Connection<Header>,
});
wire!(Header {
    id: String,
    iid: String,
    updated_at: Timestamp
});
wire!(Namespace { full_path: String });
wire!(Kind { name: String });
wire!(Item {
    id: String, iid: String, title: String, state: String, updated_at: Timestamp,
    confidential: bool, hidden: bool, #[serde(rename = "movedToId")] _moved_to_id: (), user_permissions: Permissions, work_item_type: Kind,
    #[serde(deserialize_with = "nullable")] project: Option<Id>,
    namespace: Namespace, features: Features,
});
wire!(Features {
    description: Description,
    hierarchy: Hierarchy,
    labels: Labels,
    notes: Notes,
    linked_items: Links,
});
wire!(Description { #[serde(deserialize_with = "nullable")] description: Option<String> });
wire!(Hierarchy {
    has_parent: bool, #[serde(deserialize_with = "nullable")] parent: Option<Id>,
    has_children: bool, children: Connection<Id>,
});
wire!(Labels { labels: Connection<Label> });
wire!(Label {
    id: String,
    title: String,
    updated_at: Timestamp
});
wire!(Notes { notes: Connection<Note> });
wire!(Note {
    id: String,
    noteable_id: u64,
    noteable_type: String,
    internal: bool,
    system: bool,
    body: String,
    updated_at: Timestamp,
    author: Id,
});
wire!(Links { linked_items: Linked });
wire!(Linked { page_info: PageInfo, nodes: Vec<Link> });
wire!(Link {
    link_id: String,
    link_type: String,
    link_updated_at: Timestamp,
    work_item: Id
});

impl Linked {
    pub fn complete(self) -> Result<Vec<Link>> {
        self.page_info.complete()?;
        if self.nodes.len() > 8 {
            return Err(Failure::Limit);
        }
        Ok(self.nodes)
    }
}
