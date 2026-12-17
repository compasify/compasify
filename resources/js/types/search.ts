import type { UserSummary } from './auth';
import type { IssueTypeDto, LabelDto, PriorityDto, ResolutionDto, StatusDto } from './issue';
import type { Project, TeamDto } from './org';
import type { SprintDto } from './board';

export type CustomFieldType =
    | 'short_text'
    | 'paragraph'
    | 'number'
    | 'date'
    | 'datetime'
    | 'single_select'
    | 'multi_select'
    | 'checkbox'
    | 'radio'
    | 'user_picker'
    | 'multi_user_picker'
    | 'url'
    | 'labels'
    | 'formula'
    | 'rollup'
    | 'currency'
    | 'issue_relation'
    | 'cascading_select'
    | 'key_value_list'
    | 'progress_bar';

export interface CustomFieldContextDto {
    id: number;
    custom_field_id: number;
    project_ids: number[] | null;
    issue_type_ids: number[] | null;
    default_value: unknown;
    is_required: boolean;
}

export interface CustomFieldDto {
    id: number;
    organization_id: number;
    name: string;
    field_key: string;
    field_type: CustomFieldType;
    description: string | null;
    options: string[];
    option_bundle_id?: number | null;
    entity_scope?: 'issue' | 'project' | 'version' | 'worklog';
    formula_config?: Record<string, unknown>;
    is_computed?: boolean;
    contexts?: CustomFieldContextDto[];
    is_required?: boolean;
    default_value?: unknown;
}

export interface ScreenFieldEntryDto {
    field: string;
    custom_field_id?: number | null;
    required: boolean;
    label?: string | null;
}

export interface FieldScreenDto {
    id: number;
    organization_id: number;
    name: string;
    description: string | null;
    fields_config: ScreenFieldEntryDto[];
}

export interface FieldScreenSchemeDto {
    id: number;
    organization_id: number;
    name: string;
    create_screen_id: number | null;
    edit_screen_id: number | null;
    view_screen_id: number | null;
}

export type SecurityMemberType = 'user' | 'group' | 'project_role' | 'reporter' | 'assignee' | 'project_lead';

export interface SecurityLevelMemberDto {
    id: number;
    issue_security_level_id: number;
    member_type: SecurityMemberType;
    member_id: number | null;
}

export interface IssueSecurityLevelDto {
    id: number;
    issue_security_scheme_id: number;
    name: string;
    description: string | null;
    is_default: boolean;
    members?: SecurityLevelMemberDto[];
}

export interface IssueSecuritySchemeDto {
    id: number;
    organization_id: number;
    name: string;
    description: string | null;
    levels: IssueSecurityLevelDto[];
}

export type FilterShareScope = 'private' | 'project' | 'group' | 'user' | 'team' | 'organization';
export type SubscriptionFrequency = 'hourly' | 'daily' | 'weekly' | 'cron';

export interface FilterSubscriptionDto {
    id: number;
    saved_filter_id: number;
    created_by: number;
    frequency: SubscriptionFrequency;
    cron_expr: string | null;
    recipient_type: 'self' | 'group' | 'users';
    recipient_ids: number[];
    email_when_empty: boolean;
    last_run_at: string | null;
    next_run_at: string | null;
    is_active: boolean;
}

export interface SavedFilterShareDto {
    share_type: FilterShareScope;
    target_id: number | null;
    target_name?: string | null;
    permission: 'view' | 'edit';
}

export interface SavedFilterDto {
    id: number;
    organization_id: number;
    owner_id: number;
    owner_name?: string;
    name: string;
    description: string | null;
    jql: string;
    columns: string[];
    share_scope: FilterShareScope;
    share_target_id: number | null;
    share_target_name?: string | null;
    shares?: SavedFilterShareDto[];
    is_favorite?: boolean;
    can_edit?: boolean;
    can_manage_sharing?: boolean;
    subscriptions?: FilterSubscriptionDto[];
    created_at: string;
    updated_at: string;
}

export interface NavigatorIssueDto {
    id: number;
    organization_id: number;
    project_id: number;
    project_key: string;
    project_name: string;
    key: string;
    issue_number: number;
    summary: string;
    description_text: string | null;
    issue_type: IssueTypeDto;
    status: StatusDto;
    priority: PriorityDto;
    resolution: ResolutionDto | null;
    assignee: UserSummary | null;
    reporter: UserSummary;
    team: TeamDto | null;
    sprint: SprintDto | null;
    labels: LabelDto[];
    story_points: number | null;
    original_estimate_minutes: number | null;
    remaining_estimate_minutes: number | null;
    time_spent_minutes: number;
    start_date: string | null;
    due_date: string | null;
    resolved_at: string | null;
    custom_fields: Record<string, unknown>;
    security_level_id: number | null;
    security_level_name: string | null;
    created_at: string;
    updated_at: string;
}

export interface PaginatedResult<T> {
    current_page: number;
    data: T[];
    first_page_url: string | null;
    from: number | null;
    last_page: number;
    last_page_url: string | null;
    links: { url: string | null; label: string; page: number | null; active: boolean }[];
    next_page_url: string | null;
    path: string;
    per_page: number;
    prev_page_url: string | null;
    to: number | null;
    total: number;
}

export interface JqlSuggestion {
    label: string;
    insert_text: string;
    kind: 'field' | 'operator' | 'value' | 'function' | 'keyword';
    detail: string | null;
}

export interface AutocompleteSchemaDto {
    fields: { name: string; label: string; kind: string; sortable: boolean; history_supported: boolean }[];
    projects: string[];
    statuses: string[];
    priorities: string[];
    issue_types: string[];
    resolutions: string[];
    users: string[];
    teams: string[];
    labels: string[];
    components: string[];
    versions: string[];
    sprints: string[];
    groups: string[];
    custom_fields: { id: number; name: string; field_key: string; field_type: CustomFieldType; options: string[] }[];
}

export interface NavigatorMetadataDto {
    projects: Project[];
    issueTypes: IssueTypeDto[];
    statuses: StatusDto[];
    priorities: PriorityDto[];
    resolutions: ResolutionDto[];
    labels: LabelDto[];
    users: UserSummary[];
    teams: TeamDto[];
    sprints: SprintDto[];
    customFields: CustomFieldDto[];
    securityLevels: IssueSecurityLevelDto[];
}

export type DashboardLayout = '1_col' | '2_col' | '2_col_left' | '2_col_right' | '3_col';
export type DashboardShareScope = 'private' | 'team' | 'group' | 'organization';
export type GadgetType =
    | 'assigned_to_me'
    | 'filter_results'
    | 'pie_chart'
    | 'two_dimensional'
    | 'created_vs_resolved'
    | 'sprint_health'
    | 'sprint_burndown'
    | 'activity_stream';

export interface DashboardSummaryDto {
    id: number;
    organization_id: number;
    owner_id: number;
    owner_name: string;
    name: string;
    description: string | null;
    layout: DashboardLayout;
    share_scope: DashboardShareScope;
    share_target_id: number | null;
    is_favorite: boolean;
    gadget_count: number;
    can_edit: boolean;
    updated_at: string;
}

export interface DashboardDto {
    id: number;
    organization_id: number;
    owner_id: number;
    owner?: UserSummary;
    name: string;
    description: string | null;
    layout: DashboardLayout;
    share_scope: DashboardShareScope;
    share_target_id: number | null;
    is_favorite: boolean;
}

export interface DashboardGadgetDto {
    id: number;
    dashboard_id: number;
    column_index: number;
    position: number;
    gadget_type: GadgetType;
    title: string;
    config: Record<string, unknown>;
    data: Record<string, unknown>;
}
