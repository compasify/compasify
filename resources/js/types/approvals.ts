import type { UserSummary } from '@/types/auth';

/** Someone who can be picked as a reviewer. */
export type ReviewerOption = Pick<UserSummary, 'id' | 'name' | 'email' | 'avatar_url'>;

export type ApprovalOutcome = 'pending' | 'approved' | 'changes_requested' | 'rejected' | 'cancelled' | 'superseded';

export type ApprovalVerdict = 'approved' | 'changes_requested' | 'rejected';

export type ApprovalRule = 'all' | 'any' | 'quorum';

export interface ApprovalReviewerDto {
    id: number;
    user_id: number;
    decision: 'pending' | ApprovalVerdict | 'removed' | 'handed_over';
    comment: string | null;
    decided_at: string | null;
    user: UserSummary | null;
    origin: 'assigned' | 'override';
    picked_by: 'submitter' | 'flow';
    /** Who passed this review to them. */
    handed_over_from?: UserSummary | null;
    /** Whether the person looking may take them off the step. */
    can_remove: boolean;
}

export interface ApprovalStepDto {
    id: number;
    stage_order: number;
    name: string;
    rule_mode: ApprovalRule;
    quorum_count: number;
    /** The approval flow decides who approves; its sender can neither approve alone nor weaken it. */
    required_by_flow?: boolean;
    status: 'pending' | ApprovalVerdict;
    decided_at: string | null;
    is_current: boolean;
    reviewers: ApprovalReviewerDto[];
    /** Whether the person looking may add reviewers to the step. */
    can_add: boolean;
}

export interface ApprovalEventDto {
    id: number;
    kind: string;
    stage_id: number | null;
    actor_id: number | null;
    actor: UserSummary | null;
    payload: Record<string, unknown> | null;
    created_at: string;
}

/** What the server will accept from the person looking at a request. */
export interface ApprovalActions {
    can_decide: boolean;
    can_override: boolean;
    can_cancel: boolean;
    can_change_approvers: boolean;
    /** The steps, by number, whose unanswered review this person may pass to someone else. */
    hand_over_steps: number[];
}

export interface ProjectApprovalItem extends ApprovalActions {
    request: {
        id: number;
        project_id: number | null;
        entity_type: string;
        entity_id: number;
        title: string;
        description: string | null;
        status: ApprovalOutcome;
        current_stage: number;
        requester_id: number | null;
        due_at: string | null;
        created_at: string;
        /** What was recorded about the item when it was sent; empty for older requests. */
        subject_meta: Record<string, unknown>;
    };
    requested_by: UserSummary | null;
    steps: ApprovalStepDto[];
    events: ApprovalEventDto[];
    /** An open request whose item is no longer what reviewers were sent. */
    has_newer_changes: boolean;
}

export type ApprovalPreset = 'submitter_choice' | 'team_lead' | 'team_lead_then_admins' | 'fixed_approvers' | 'custom';

/** Where a step finds its approvers. Only people and groups carry ids. */
export interface ApprovalFlowSource {
    type: 'users' | 'groups' | 'submitter_team_lead' | 'subject_admins' | 'submitter_choice';
    ids?: number[];
}

export interface ApprovalFlowStep {
    name?: string;
    rule: { mode: ApprovalRule; count: number };
    sources: ApprovalFlowSource[];
}

export interface ApprovalFlowOptions {
    users: ReviewerOption[];
    groups: { id: number; name: string }[];
}

export interface ApprovalFlowSettings {
    configured: boolean;
    flow: { preset: ApprovalPreset; steps: ApprovalFlowStep[] };
    options: ApprovalFlowOptions;
}

export interface ApproverPreviewStep {
    step: number;
    name: string;
    rule: { mode: ApprovalRule; count: number };
    approvers: { user: UserSummary; picked_by: 'submitter' | 'flow' }[];
    /** Someone other than the sender has to approve this step. */
    required_by_flow: boolean;
    accepts_choice: boolean;
    choice_reason:
        | null
        | 'submitter_choice'
        | 'no_team_lead'
        | 'submitter_is_team_lead'
        | 'no_eligible_approver'
        | 'not_enough_approvers';
    /** How many more people the step needs before the request can be sent. */
    missing: number;
}

export interface ApproverPreviewDto {
    /** False while nobody chose a flow: the sender simply picks the reviewers. */
    configured: boolean;
    steps: ApproverPreviewStep[];
    preview_token: string;
}

/** People the sender picked, by step number. */
export type ApproverChoices = Record<string, ReviewerOption[]>;

export type ApprovalInboxTab = 'waiting' | 'sent' | 'done';

export interface ApprovalInboxItem {
    id: number;
    entity_type: string;
    entity_id: number;
    title: string;
    status: ApprovalOutcome;
    /** Where the request is shown and answered. */
    url: string;
    /** The item itself, when that is another page. */
    item_url: string | null;
    requested_by: UserSummary | null;
    step: { name: string; number: number; total: number } | null;
    due_at: string | null;
    overdue: boolean;
    created_at: string;
    decided_at: string | null;
}
