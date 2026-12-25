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

/** A board together with the current state of the issues on it. */
export interface WhiteboardPayload {
    whiteboard: { id: number; title: string; version: number; elements_json: unknown };
    issues: WhiteboardIssue[];
    /** Only for the board of a docs page: what saving it did to the page. */
    page?: Pick<PageDto, 'approval_status' | 'edited_after_approval' | 'updated_at'>;
}
