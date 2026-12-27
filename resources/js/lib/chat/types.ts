export type ConversationKind = 'public' | 'private' | 'project' | 'direct' | 'group';
export type NotifyLevel = 'all' | 'mentions' | 'none';

export interface ChatPerson {
    id: number;
    name: string;
    avatar_url: string | null;
    job_title: string | null;
}

export interface ChatListItem {
    id: number;
    kind: ConversationKind;
    name: string;
    topic: string;
    project_id: number | null;
    /** The others in a direct conversation; empty for channels. */
    people: ChatPerson[];
    last_seq: number;
    last_message_at: string | null;
    last_read_seq: number;
    notify: NotifyLevel;
    is_starred: boolean;
    unread: number;
    mentions: number;
}

export interface ChatDetails {
    id: number;
    kind: ConversationKind;
    name: string;
    topic: string;
    project_id: number | null;
    archived: boolean;
    /** Someone inactive has left; only direct conversations still show them. */
    members: (ChatPerson & { is_owner: boolean; is_active: boolean })[];
    is_member: boolean;
    last_read_seq: number | null;
    notify: NotifyLevel | null;
    is_starred: boolean;
    can_post: boolean;
    can_manage: boolean;
}

export interface ChatChannel {
    id: number;
    kind: ConversationKind;
    name: string;
    topic: string;
    archived: boolean;
    is_member: boolean;
}

export interface ChatFile {
    id: number;
    filename: string;
    mime_type: string;
    size_bytes: number;
    url: string;
}

export interface ChatNode {
    type: string;
    text?: string;
    attrs?: Record<string, unknown>;
    marks?: { type: string; attrs?: Record<string, unknown> }[];
    content?: ChatNode[];
}

export interface ChatMessage {
    id: number;
    conversation_id: number;
    parent_id: number | null;
    seq: number;
    change: number;
    client_id: string;
    author: ChatPerson | null;
    body: ChatNode | null;
    attachments: ChatFile[];
    reactions: { emoji: string; user_ids: number[] }[];
    issue_ids: number[];
    reply_count: number;
    last_reply_at: string | null;
    edited: boolean;
    deleted: boolean;
    pinned: boolean;
    created_at: string;
}

/** A message on its way to the server, shown at once. */
export interface PendingMessage {
    client_id: string;
    parent_id: number | null;
    body: ChatNode;
    files: ChatFile[];
    failed: string | null;
}

export interface ChatSignal {
    conversation_id: number;
    what: 'sent' | 'message' | 'conversation' | 'read';
    change: number;
    seq: number;
    parent_id: number | null;
    author_id: number | null;
    mentioned_user_ids: number[];
}

export interface IssueCard {
    id: number;
    key: string;
    asked_key?: string;
    summary: string;
    url: string;
    status: { name: string; category?: string; color?: string | null };
    assignee: { id: number; name: string; avatar_url?: string | null } | null;
}

export interface PageCard {
    id: number;
    title: string;
    content_type: string;
    emoji: string | null;
    url: string;
}
