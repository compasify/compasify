import type { UserSummary } from './auth';
import type { AvailableTransitionDto, SprintDto } from './board';
import type { LinkedPage } from './docs';
import type { CustomFieldDto, IssueSecurityLevelDto, ScreenFieldEntryDto } from './search';
import type { Project, TeamDto } from './org';

export interface MergeRequestSummary {
    title: string;
    url: string;
    status: string;
}

export type LinkedDocDto = LinkedPage;

export type StatusCategory = 'to_do' | 'in_progress' | 'done';

export interface IssueTypeDto {
    id: number;
    organization_id: number;
    name: string;
    slug: string;
    description: string | null;
    icon: string;
    color: string;
    hierarchy_level: number;
    is_subtask: boolean;
    is_system: boolean;
}

export interface StatusDto {
    id: number;
    organization_id: number;
    name: string;
    slug: string;
    category: StatusCategory;
    description: string | null;
    is_system: boolean;
}

export interface PriorityDto {
    id: number;
    organization_id: number;
    name: string;
    slug: string;
    rank: number;
    color: string;
    icon: string;
    is_default: boolean;
}

export interface ResolutionDto {
    id: number;
    organization_id: number;
    name: string;
    slug: string;
    description: string | null;
    is_default: boolean;
}

export interface LabelDto {
    id: number;
    organization_id: number;
    name: string;
    color: string | null;
}

export interface ComponentDto {
    id: number;
    project_id: number;
    name: string;
    description: string | null;
    lead_id: number | null;
    lead?: UserSummary | null;
    default_assignee_type?: string;
    issue_count?: number;
}

export type VersionSharingScope = 'none' | 'descendants' | 'hierarchy' | 'tree' | 'system';

export interface VersionDto {
    id: number;
    project_id: number;
    name: string;
    description: string | null;
    status: 'unreleased' | 'released' | 'archived';
    sharing_scope?: VersionSharingScope;
    start_date?: string | null;
    release_date?: string | null;
    released_at?: string | null;
    lead_id?: number | null;
    release_notes?: string | null;
}

export interface IssueSummaryDto {
    id: number;
    key: string;
    summary: string;
    issue_type: IssueTypeDto;
    status: StatusDto;
    priority: PriorityDto;
    assignee: UserSummary | null;
    story_points: number | null;
    parent_id: number | null;
    epic_id: number | null;
    archived_at?: string | null;
    updated_at: string;
    reporter?: UserSummary | null;
    sprint?: SprintDto | null;
    description_excerpt?: string | null;
    rank?: string;
    is_flagged?: boolean;
    due_date?: string | null;
    created_at?: string;
    original_estimate_minutes?: number | null;
    remaining_estimate_minutes?: number | null;
    time_spent_minutes?: number;
    sigma_original_estimate_minutes?: number;
    sigma_remaining_estimate_minutes?: number;
    sigma_time_spent_minutes?: number;
    sigma_progress_pct?: number | null;
    subtask_count?: number;
    subtask_done_count?: number;
    comments_count?: number;
    confluence_count?: number;
    dev_links_count?: number;
    linked_issues_count?: number;
    agent_sessions_count?: number;
    components?: ComponentDto[];
    fix_versions?: VersionDto[];
    labels?: LabelDto[];
}

export type SchedulingMode = 'auto' | 'manual';
export type ScheduleConstraintType = 'asap' | 'alap' | 'mso' | 'mfo' | 'snet' | 'snlt' | 'fnet' | 'fnlt';
export type ScheduleTaskType = 'fixed_units' | 'fixed_duration' | 'fixed_work';
export type PercentCompleteMode = 'work_based' | 'status_based' | 'manual';
export type DurationUnit = 'minute' | 'hour' | 'day' | 'week' | 'month';
export type TimeBasis = 'working' | 'elapsed';
export type DependencyKind = 'fs' | 'ss' | 'ff' | 'sf';
export type LagUnit = 'minute' | 'hour' | 'day' | 'week' | 'percent';

export type RollupProgressMode = 'weighted' | 'average';

export interface OrganizationHierarchyLevelDto {
    id: number;
    organization_id: number;
    level: number;
    name: string;
    slug: string;
    is_subtask_level: boolean;
    color: string;
}

export interface IssuePlacementDto {
    id: number;
    project_id: number;
    project_key: string;
    project_name: string;
    board_column_override?: number | null;
}

export interface IssueDetailDto {
    id: number;
    organization_id: number;
    project_id: number;
    key: string;
    issue_number: number;
    summary: string;
    description_json: Record<string, unknown> | null;
    description_text: string | null;
    description_version: number;
    issue_type_id: number;
    status_id: number;
    priority_id: number;
    resolution_id: number | null;
    assignee_id: number | null;
    team_id: number | null;
    reporter_id: number;
    parent_id: number | null;
    epic_id: number | null;
    sprint_id?: number | null;
    story_points: number | null;
    original_estimate_minutes: number | null;
    remaining_estimate_minutes: number | null;
    time_spent_minutes: number;
    start_date: string | null;
    due_date: string | null;
    resolved_at: string | null;
    scheduling_mode?: SchedulingMode;
    constraint_type?: ScheduleConstraintType;
    constraint_date?: string | null;
    deadline_date?: string | null;
    task_type?: ScheduleTaskType;
    effort_driven?: boolean;
    is_inactive?: boolean;
    percent_complete_mode?: PercentCompleteMode;
    manual_percent_complete?: number | null;
    duration_minutes?: number | null;
    duration_unit?: DurationUnit;
    duration_basis?: TimeBasis;
    is_milestone?: boolean;
    leveling_delay_minutes?: number;
    rolled_up_start_date?: string | null;
    rolled_up_due_date?: string | null;
    rolled_up_estimate_minutes?: number | null;
    rolled_up_spent_minutes?: number | null;
    rolled_up_percent_done?: number | null;
    rollup_children_total?: number;
    rollup_children_done?: number;
    rollup_progress_mode?: RollupProgressMode;
    is_on_hold?: boolean;
    on_hold_reason?: string | null;
    placements?: IssuePlacementDto[];
    hierarchy_levels?: OrganizationHierarchyLevelDto[];
    archived_at?: string | null;
    archived_by?: number | null;
    is_flagged?: boolean;
    created_at: string;
    updated_at: string;
    project: Project;
    issue_type: IssueTypeDto;
    status: StatusDto;
    priority: PriorityDto;
    resolution: ResolutionDto | null;
    assignee: UserSummary | null;
    team: TeamDto | null;
    reporter: UserSummary;
    parent: IssueSummaryDto | null;
    epic: { id: number; key: string; summary: string } | null;
    sprint?: SprintDto | null;
    custom_fields?: Record<string, unknown>;
    security_level_id?: number | null;
    security_level?: IssueSecurityLevelDto | null;
    labels: LabelDto[];
    components: ComponentDto[];
    fix_versions: VersionDto[];
    affects_versions: VersionDto[];
}

export interface CommentReactionGroupDto {
    emoji: string;
    count: number;
    reacted_by_me: boolean;
    user_names: string[];
}

export interface CommentDto {
    id: number;
    issue_id: number;
    parent_comment_id?: number | null;
    is_internal?: boolean;
    resolved_at?: string | null;
    resolved_by?: number | null;
    author: UserSummary;
    body_json: Record<string, unknown>;
    body_text: string;
    edited_at: string | null;
    created_at: string;
    updated_at: string;
    reactions: CommentReactionGroupDto[];
    can_edit: boolean;
    can_delete: boolean;
}

export interface ActivityDto {
    id: number;
    actor: UserSummary | null;
    action: 'created' | 'updated' | 'commented' | 'worklog' | 'linked' | 'attached' | 'moved';
    field_name: string | null;
    old_display: string | null;
    new_display: string | null;
    created_at: string;
}

export interface AttachmentDto {
    id: number;
    filename: string;
    mime_type: string;
    size_bytes: number;
    uploader: UserSummary;
    url: string;
    download_url: string;
    created_at: string;
}

export type IssueLinkType =
    | 'blocks'
    | 'precedes'
    | 'copied_to'
    | 'clones'
    | 'duplicates'
    | 'relates_to'
    | 'causes'
    | 'connects_to'
    | 'implements'
    | 'reviews'
    | 'merged_into';

export interface IssueLinkDto {
    id: number;
    direction: 'inward' | 'outward';
    link_type: IssueLinkType;
    delay_days?: number;
    dependency_type?: DependencyKind;
    lag_value?: number;
    lag_unit?: LagUnit;
    lag_basis?: TimeBasis;
    label: string;
    related_issue: IssueSummaryDto;
}

export interface IssueWebLinkDto {
    id: number;
    issue_id: number;
    url: string;
    title: string;
    created_by: number;
    created_at: string;
}

export interface WorklogDto {
    id: number;
    author: UserSummary;
    time_spent_minutes: number;
    started_at: string;
    description: string | null;
    created_at: string;
    can_delete: boolean;
}

export interface NotificationDto {
    id: number;
    organization_id: number;
    user_id: number;
    issue_id: number | null;
    actor_id: number | null;
    event_type: string;
    title: string;
    body: string;
    url: string;
    read_at: string | null;
    created_at: string;
}

export interface IssuePermissions {
    canCreate?: boolean;
    canEdit: boolean;
    canAssign: boolean;
    canTransition: boolean;
    canDelete: boolean;
    canComment: boolean;
    canWork: boolean;
    canLink: boolean;
    canManageWatchers: boolean;
    canAdminister?: boolean;
}

export interface IssueMetadata {
    issueTypes: IssueTypeDto[];
    statuses: StatusDto[];
    priorities: PriorityDto[];
    resolutions: ResolutionDto[];
    labels: LabelDto[];
    components: ComponentDto[];
    versions: VersionDto[];
    sprints?: SprintDto[];
    users: UserSummary[];
    teams: TeamDto[];
    projects: Project[];
    epics: { id: number; key: string; summary: string }[];
    availableTransitions?: AvailableTransitionDto[];
    customFields?: CustomFieldDto[];
    allCustomFields?: CustomFieldDto[];
    securityLevels?: IssueSecurityLevelDto[];
    editScreenFields?: ScreenFieldEntryDto[];
    viewScreenFields?: ScreenFieldEntryDto[];
}

export interface IssuePreviewDto {
    id: number;
    key: string;
    summary: string;
    status: StatusDto;
    priority: PriorityDto;
    issue_type: IssueTypeDto;
    assignee: UserSummary | null;
    url: string;
}

export interface DescriptionConflictPayload {
    conflict: true;
    current_description_version: number;
    current_description_json: Record<string, unknown> | null;
    updated_by: string | null;
    updated_at: string;
}

export interface PresenceMember {
    id: number | string;
    name: string;
    avatar_url?: string | null;
}

export interface MentionUserItem {
    id: number;
    mention_id: string;
    name: string;
    email: string;
    avatar_url: string | null;
    job_title: string | null;
}

export interface MentionTeamItem {
    id: number;
    mention_id: string;
    name: string;
    handle: string;
    avatar_color: string;
}

export interface MentionSearchResponse {
    users: MentionUserItem[];
    teams: MentionTeamItem[];
}

export interface ConvertedSubtaskDto {
    id: number;
    key: string;
    summary: string;
    url: string;
}

export interface ChecklistItemDto {
    id: number;
    issue_id: number;
    title: string;
    is_completed: boolean;
    position: number;
    assignee_id: number | null;
    assignee: UserSummary | null;
    due_date?: string | null;
    converted_issue_id: number | null;
    converted_issue: ConvertedSubtaskDto | null;
    created_at: string;
    updated_at: string;
}

export interface IssueTemplateDto {
    id: number;
    organization_id: number;
    project_id: number | null;
    issue_type_id: number | null;
    name: string;
    description: string | null;
    summary_prefix: string | null;
    description_json: Record<string, unknown> | null;
    description_html: string | null;
    default_priority_id: number | null;
    default_labels: string[];
    is_default: boolean;
    created_by: number | null;
    created_at: string;
    updated_at: string;
}

export type NotificationEmailMode = 'instant' | 'digest' | 'off';

export interface NotificationPreferencesDto {
    channel_in_app: boolean;
    email_mode: NotificationEmailMode;
    digest_hour_utc: number;
}

export interface InboxNotificationDto extends NotificationDto {
    is_muted?: boolean;
}

export interface TrashIssueDto {
    id: number;
    key: string;
    summary: string;
    issue_type: IssueTypeDto;
    status: StatusDto;
    priority: PriorityDto;
    deleted_at: string | null;
    deleted_by: number | null;
    deleted_by_user: UserSummary | null;
    can_restore: boolean;
    can_purge: boolean;
}

export interface TrashDocDto {
    id: number;
    title: string;
    icon_emoji: string | null;
    deleted_at: string | null;
    deleted_by: number | null;
    deleted_by_user: UserSummary | null;
    can_restore: boolean;
    can_purge: boolean;
}

export interface TrashAttachmentDto {
    id: number;
    issue_id: number;
    issue_key: string;
    filename: string;
    mime_type: string;
    size_bytes: number;
    deleted_at: string | null;
    deleted_by: number | null;
    deleted_by_user: UserSummary | null;
    can_restore: boolean;
    can_purge: boolean;
}
