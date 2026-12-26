import type { UserSummary } from './auth';
import type { PageDto } from './docs';
import type { IssueTypeDto, StatusDto } from './issue';

export interface WhiteboardIssue {
    id: number;
    key: string;
    project_id: number;
    summary: string;
    status: StatusDto;
    issue_type: IssueTypeDto;
    assignee?: UserSummary | null;
}

export interface WhiteboardSummary {
    id: number;
    title: string;
    updated_at: string;
    can_delete: boolean;
}

export type WhiteboardPerson = Pick<UserSummary, 'id' | 'name' | 'avatar_url'>;

export interface WhiteboardComment {
    id: number;
    /** The first comment of the thread this one answers. */
    parent_id: number | null;
    /** The element the thread is about; its place then counts from the corner of that element. */
    element_id: string | null;
    x: number;
    y: number;
    body: string;
    resolved: boolean;
    edited: boolean;
    created_at: string;
    author: WhiteboardPerson;
    can_edit: boolean;
    can_delete: boolean;
}

export interface WhiteboardVoting {
    id: number;
    title: string;
    votes_each: number;
    is_anonymous: boolean;
    ended: boolean;
    voters: number;
    /** The reader's own votes by element. */
    mine: Record<string, number>;
    /** Empty until the voting ends. */
    results: Record<string, { count: number; names: string[] }>;
}

export interface WhiteboardTimer {
    seconds: number;
    /** When a running timer ends by the clock of this browser. */
    endsAt: number | null;
}

/** What people share on a board besides its elements. */
export interface WhiteboardRoomPayload {
    id: number;
    me: number;
    can_edit: boolean;
    can_comment: boolean;
    comments: WhiteboardComment[];
    voting: WhiteboardVoting | null;
    timer: { running: boolean; seconds: number } | null;
    is_private: boolean;
    private_by_id: number | null;
    /** Whoever added an element or started the private round. */
    people: WhiteboardPerson[];
}

export type WhiteboardRoom = Omit<WhiteboardRoomPayload, 'timer'> & { timer: WhiteboardTimer | null };

/** A board together with the current state of the issues on it. */
export interface WhiteboardPayload {
    whiteboard: { id: number; title: string; version: number; elements_json: unknown };
    issues: WhiteboardIssue[];
    room: WhiteboardRoomPayload;
    /** Only for the board of a docs page: what saving it did to the page. */
    page?: Pick<PageDto, 'approval_status' | 'edited_after_approval' | 'updated_at'>;
}
