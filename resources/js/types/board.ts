import type { UserSummary } from './auth';
import type {
    ComponentDto,
    IssueTypeDto,
    LabelDto,
    PriorityDto,
    ResolutionDto,
    StatusCategory,
    StatusDto,
    VersionDto,
} from './issue';
import type { CustomFieldDto } from './search';
import type { IssueDevLinkDto } from './automation';
import type { Project, TeamDto } from './org';

export type BoardType = 'scrum' | 'kanban';
export type SwimlaneBy = 'none' | 'epic' | 'assignee' | 'stories' | 'priority' | 'query';
export type BoardSwimlaneBy = SwimlaneBy | 'labels' | 'subtask' | 'team' | 'project' | 'issue_type';
export type SprintState = 'future' | 'active' | 'closed';

export interface SprintCompletionCountsDto {
    sprint_id: number;
    total_count: number;
    done_count: number;
    incomplete_count: number;
}

export interface StatusTimeStatDto {
    status_id: number;
    status_name: string;
    status_category: StatusCategory;
    total_seconds: number;
    avg_seconds: number;
    issue_count: number;
}

export interface SprintDto {
    id: number;
    project_id: number;
    name: string;
    goal: string | null;
    state: SprintState;
    position: number;
    start_date: string | null;
    end_date: string | null;
    started_at: string | null;
    closed_at: string | null;
}

export interface BoardCardLayout {
    show_key?: boolean;
    show_assignee?: boolean;
    show_priority?: boolean;
    show_story_points?: boolean;
    show_labels?: boolean;
    show_epic?: boolean;
    show_due_date?: boolean;
}

export interface ExtendedBoardCardLayout extends BoardCardLayout {
    show_flagged?: boolean;
    show_development?: boolean;
    show_versions?: boolean;
}

export interface SwimlaneQueryItem {
    name: string;
    filter_spec: Record<string, unknown>;
    cql?: string | null;
}

export type BoardColumnAxis = 'status' | 'assignee' | 'fix_version' | 'priority' | 'parent';

export interface BoardDto {
    id: number;
    organization_id?: number;
    project_id: number | null;
    name: string;
    board_type: BoardType;
    swimlane_by: BoardSwimlaneBy;
    swimlane_queries: SwimlaneQueryItem[];
    card_layout: ExtendedBoardCardLayout;
    saved_filter_id?: number | null;
    filter_cql?: string | null;
    column_axis?: BoardColumnAxis;
    is_default?: boolean;
    position?: number;
}

export interface BoardColumnDto {
    id: number;
    board_id: number;
    name: string;
    position: number;
    min_wip: number | null;
    max_wip: number | null;
    status_ids: number[];
}

export interface BoardQuickFilterDto {
    id: number;
    board_id: number;
    name: string;
    filter_spec: Record<string, unknown>;
    cql: string | null;
    position: number;
}

export interface TransitionFieldConfig {
    field: string;
    required: boolean;
    label?: string | null;
}

export interface AvailableTransitionDto {
    id: number;
    workflow_id: number;
    name: string;
    description: string | null;
    from_status_id: number | null;
    to_status_id: number;
    to_status: StatusDto;
    allowed: boolean;
    denial_reason: string | null;
    transition_fields: TransitionFieldConfig[];
    field_screen_id?: number | null;
    requires_comment: boolean;
    requires_screen: boolean;
}

export interface EpicSummaryMini {
    id: number;
    key: string;
    summary: string;
    color: string;
}

export interface EpicBacklogProgressDto {
    id: number;
    key: string;
    summary: string;
    color: string;
    total_count: number;
    done_count: number;
    total_points: number;
    done_points: number;
}

export interface BoardIssueDto {
    id: number;
    project_id?: number;
    key: string;
    summary: string;
    description_text: string | null;
    issue_type_id: number;
    status_id: number;
    priority_id: number;
    resolution_id: number | null;
    assignee_id: number | null;
    team_id: number | null;
    reporter_id: number;
    parent_id: number | null;
    epic_id: number | null;
    sprint_id: number | null;
    rank: string;
    story_points: number | null;
    due_date: string | null;
    start_date: string | null;
    resolved_at?: string | null;
    updated_at: string;
    issue_type: IssueTypeDto;
    status: StatusDto;
    priority: PriorityDto;
    assignee: UserSummary | null;
    team?: TeamDto | null;
    labels: LabelDto[];
    components: ComponentDto[];
    fix_versions: VersionDto[];
    epic: EpicSummaryMini | null;
    is_blocked: boolean;
    is_flagged: boolean;
    is_on_hold?: boolean;
    on_hold_reason?: string | null;
    subtask_count: number;
    dev_links?: IssueDevLinkDto[];
    custom_fields?: Record<string, unknown>;
    security_level_id?: number | null;
    available_transitions: AvailableTransitionDto[];
}

export interface BoardMetadata {
    issueTypes: IssueTypeDto[];
    statuses: StatusDto[];
    priorities: PriorityDto[];
    resolutions: ResolutionDto[];
    users: UserSummary[];
    teams: TeamDto[];
    epics: EpicSummaryMini[];
    components: ComponentDto[];
    versions: VersionDto[];
    labels: LabelDto[];
    customFields?: CustomFieldDto[];
}

export interface BoardPermissions {
    canCreate: boolean;
    canEdit: boolean;
    canTransition: boolean;
    canAssign: boolean;
    canDelete?: boolean;
    canLink?: boolean;
    canComment?: boolean;
    canWork?: boolean;
    canManageSprints: boolean;
    canAdminister: boolean;
}

export interface WorkflowStatusDto {
    id: number;
    workflow_id: number;
    status_id: number;
    pos_x: number;
    pos_y: number;
    is_initial: boolean;
    status: StatusDto;
}

export interface WorkflowTransitionDto {
    id: number;
    workflow_id: number;
    from_status_id: number | null;
    to_status_id: number;
    name: string;
    description: string | null;
    transition_fields: TransitionFieldConfig[];
    conditions: Record<string, unknown>[];
    validators: unknown;
    validator_errors?: { index: number | null; message: string }[];
    post_functions: Record<string, unknown>[];
    field_screen_id?: number | null;
}

export interface WorkflowDto {
    id: number;
    organization_id: number;
    name: string;
    description: string | null;
    is_default: boolean;
    statuses: WorkflowStatusDto[];
    transitions: WorkflowTransitionDto[];
}

export interface WorkflowSchemeEntryDto {
    id: number;
    workflow_scheme_id: number;
    issue_type_id: number | null;
    workflow_id: number;
}

export interface WorkflowSchemeDto {
    id: number;
    organization_id: number;
    name: string;
    description: string | null;
    is_default: boolean;
    entries: WorkflowSchemeEntryDto[];
}

export interface BoardPageProps {
    project: Project;
    board: BoardDto;
    columns: BoardColumnDto[];
    quickFilters: BoardQuickFilterDto[];
    activeSprint: SprintDto | null;
    futureSprints: SprintDto[];
    issues: BoardIssueDto[];
    querySwimlanes: { name: string; issue_ids: number[] }[];
    activeQuickFilterIds: number[];
    searchQuery: string;
    cqlQuery?: string;
    cqlError?: string | null;
    activeSprintCounts?: SprintCompletionCountsDto | null;
    statusTimeStats?: StatusTimeStatDto[];
    permissions: BoardPermissions;
    metadata: BoardMetadata;
}
