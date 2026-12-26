import type { SharedPageProps } from './auth';
import type { UserSummary } from './auth';
import type { AvailableTransitionDto, BoardMetadata, BoardPermissions, SprintDto } from './board';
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
import type { Project, TeamDto } from './org';

// ============================================================================
// R1: Dynamic Table / Spreadsheet Lens & Saved Table Views
// ============================================================================

export interface TableColumnConfig {
    key: string;
    visible: boolean;
    width?: number;
    pinned?: 'left' | 'right' | null;
    order: number;
}

export type FormulaFormat = 'number' | 'percent' | 'currency' | 'text' | 'boolean' | 'date';

export interface FormulaColumnConfig {
    id: string;
    key: string;
    name: string;
    expression: string;
    format: FormulaFormat;
}

export type FormulaErrorCode = 'DIV_ZERO' | 'SYNTAX_ERROR' | 'UNKNOWN_FIELD' | 'CYCLE' | 'TYPE_ERROR';

export type FormulaValue = number | string | boolean | null;

export type FormulaEvalResult =
    | { ok: true; value: FormulaValue }
    | { ok: false; code: FormulaErrorCode; message: string };

export type RollupAggregation = 'sum' | 'avg' | 'min' | 'max' | 'count' | 'percent_done';
export type RollupScope = 'direct' | 'subtree';

export interface RollupColumnConfig {
    id: string;
    key: string;
    name: string;
    source_field: string;
    aggregation: RollupAggregation;
    scope: RollupScope;
    format?: FormulaFormat;
}

export type ConditionalOperator =
    | 'eq'
    | 'neq'
    | 'contains'
    | 'gt'
    | 'gte'
    | 'lt'
    | 'lte'
    | 'between'
    | 'is_empty'
    | 'is_not_empty'
    | 'is_overdue';

export type ConditionalTone = 'danger' | 'warning' | 'success' | 'info' | 'purple' | 'neutral';

export interface ConditionalFormattingRule {
    id: string;
    name?: string;
    enabled: boolean;
    priority: number;
    field: string;
    operator: ConditionalOperator;
    value?: string | number | null;
    value_to?: string | number | null;
    target: 'row' | 'cell';
    tone: ConditionalTone;
    bg_color?: string | null;
    text_color?: string | null;
}

export interface TableSortItem {
    id: string;
    desc: boolean;
}

export interface TableViewDto {
    id: number;
    organization_id: number;
    project_id: number;
    created_by: number;
    name: string;
    is_default: boolean;
    is_shared: boolean;
    columns_config: TableColumnConfig[];
    formula_columns: FormulaColumnConfig[];
    rollup_columns: RollupColumnConfig[];
    group_by: string | null;
    sort_config: TableSortItem[];
    conditional_rules: ConditionalFormattingRule[];
    filters_config: Record<string, unknown>;
    can_edit?: boolean;
    created_at: string;
    updated_at: string;
}

export interface TableIssueRowDto {
    id: number;
    key: string;
    issue_number: number;
    summary: string;
    issue_type_id: number;
    issue_type: IssueTypeDto;
    status_id: number;
    status: StatusDto;
    priority_id: number;
    priority: PriorityDto;
    assignee_id: number | null;
    assignee: UserSummary | null;
    team_id: number | null;
    team: TeamDto | null;
    sprint_id: number | null;
    sprint: SprintDto | null;
    parent_id: number | null;
    epic_id: number | null;
    story_points: number | null;
    original_estimate_minutes: number | null;
    remaining_estimate_minutes: number | null;
    time_spent_minutes: number;
    start_date: string | null;
    due_date: string | null;
    labels: LabelDto[];
    custom_fields: Record<string, unknown>;
    rank?: string;
    is_flagged: boolean;
    is_watching?: boolean;
    has_voted?: boolean;
    archived_at: string | null;
    created_at: string;
    updated_at: string;
}

export interface TableDataResponse {
    total: number;
    offset: number;
    limit: number;
    has_more: boolean;
    rows: TableIssueRowDto[];
}

export interface ProjectIssuesTablePageProps extends SharedPageProps {
    project: Project;
    issues: TableIssueRowDto[];
    totalCount: number;
    hasMore: boolean;
    canCreate: boolean;
    canEdit: boolean;
    canAssign: boolean;
    canTransition: boolean;
    canDelete?: boolean;
    canLink?: boolean;
    canManageSprints?: boolean;
    canComment?: boolean;
    canWork?: boolean;
    activeFilterLabel?: string | null;
    issueTypes: IssueTypeDto[];
    statuses: StatusDto[];
    priorities: PriorityDto[];
    resolutions?: ResolutionDto[];
    users: UserSummary[];
    teams: TeamDto[];
    sprints: SprintDto[];
    labels: LabelDto[];
    epics: { id: number; key: string; summary: string }[];
    customFields: CustomFieldDto[];
    savedTableViews: TableViewDto[];
}

// ============================================================================
// R2: Project Calendar & My Tasks
// ============================================================================

export type CalendarViewMode = 'month' | 'week';

export interface CalendarIssueDto {
    id: number;
    project_id: number;
    key: string;
    summary: string;
    issue_type_id: number;
    status_id: number;
    priority_id: number;
    assignee_id: number | null;
    epic_id: number | null;
    sprint_id: number | null;
    is_flagged: boolean;
    start_date: string | null;
    due_date: string | null;
    story_points: number | null;
    issue_type: IssueTypeDto;
    status: StatusDto;
    priority: PriorityDto;
    assignee: UserSummary | null;
    labels: LabelDto[];
}

export type CalendarSprintDto = SprintDto;
export type CalendarReleaseDto = VersionDto;

export interface CalendarMetadata extends Pick<BoardMetadata, 'resolutions' | 'teams'> {
    issueTypes: IssueTypeDto[];
    subtaskTypes: IssueTypeDto[];
    statuses: StatusDto[];
    priorities: PriorityDto[];
    users: UserSummary[];
    labels: LabelDto[];
    epics: { id: number; key: string; summary: string }[];
    sprints: SprintDto[];
}

export interface ProjectCalendarPageProps extends SharedPageProps {
    project: Project;
    view: CalendarViewMode;
    anchorDate: string;
    rangeStart: string;
    rangeEnd: string;
    issues: CalendarIssueDto[];
    sprints: CalendarSprintDto[];
    releases: CalendarReleaseDto[];
    metadata: CalendarMetadata;
    permissions: BoardPermissions;
}

export type MyTasksGroupBy = 'due_date' | 'status';
export type DueDateBucket = 'overdue' | 'today' | 'this_week' | 'later' | 'no_due_date';

export interface MyTaskIssueDto {
    id: number;
    organization_id: number;
    organization_name: string;
    project_id: number;
    project_key: string;
    project_name: string;
    project_avatar_color: string;
    key: string;
    summary: string;
    issue_type: IssueTypeDto;
    status: StatusDto;
    priority: PriorityDto;
    assignee: UserSummary | null;
    start_date: string | null;
    due_date: string | null;
    story_points: number | null;
    due_bucket: DueDateBucket;
    status_category: StatusCategory;
    can_edit: boolean;
    can_transition: boolean;
    labels: LabelDto[];
    available_transitions?: AvailableTransitionDto[];
}

export interface MyTaskGroupSummaryDto {
    key: string;
    label: string;
    count: number;
    items: MyTaskIssueDto[];
}

export interface MyTasksPageProps extends SharedPageProps {
    groupBy: MyTasksGroupBy;
    selectedOrgId: number | null;
    selectedProjectId: number | null;
    searchQuery: string;
    organizations: { id: number; name: string }[];
    projects: { id: number; organization_id: number; key: string; name: string }[];
    statuses: StatusDto[];
    resolutions: ResolutionDto[];
    groups: MyTaskGroupSummaryDto[];
    tasks: MyTaskIssueDto[];
    today: string;
}

// ============================================================================
// R3: Goals / OKRs / Portfolios
// ============================================================================

export type GoalLevel = 'organization' | 'portfolio' | 'quarterly' | 'project';
export type GoalStatus = 'on_track' | 'at_risk' | 'behind' | 'completed' | 'paused';
export type KeyResultMetricType = 'percentage' | 'number' | 'currency' | 'boolean';
export type GoalEntityType = 'project' | 'epic' | 'issue';

export interface GoalLinkEntitySummary {
    id: number;
    entity_type: GoalEntityType;
    entity_id: number;
    key_or_code: string;
    title: string;
    subtitle?: string | null;
    progress_percent: number;
    status_label?: string | null;
    archived?: boolean;
    url?: string | null;
}

export interface GoalLinkDto {
    id: number;
    organization_id: number;
    goal_id: number;
    key_result_id: number | null;
    entity_type: GoalEntityType;
    entity_id: number;
    created_by: number;
    created_at: string;
    entity?: GoalLinkEntitySummary | null;
}

export interface KeyResultDto {
    id: number;
    organization_id: number;
    goal_id: number;
    owner_id: number;
    owner: UserSummary;
    title: string;
    metric_type: KeyResultMetricType;
    start_value: number;
    target_value: number;
    current_value: number;
    weight: number;
    progress_percent: number;
    auto_calculate: boolean;
    position: number;
    links: GoalLinkDto[];
    created_at: string;
    updated_at: string;
}

export interface GoalDto {
    id: number;
    organization_id: number;
    project_id: number | null;
    project?: { id: number; key: string; name: string; avatar_color: string } | null;
    parent_goal_id: number | null;
    owner_id: number;
    owner: UserSummary;
    title: string;
    description: string | null;
    timeframe: string;
    level: GoalLevel;
    status: GoalStatus;
    target_value: number;
    current_value: number;
    progress_percent: number;
    auto_calculate: boolean;
    due_date: string | null;
    key_results: KeyResultDto[];
    links: GoalLinkDto[];
    child_goals?: GoalDto[];
    can_edit: boolean;
    can_delete: boolean;
    created_at: string;
    updated_at: string;
}

export interface GoalLinkableTargetsDto {
    projects: { id: number; key: string; name: string }[];
    epics: { id: number; project_id: number; key: string; summary: string }[];
    issues: { id: number; project_id: number; key: string; summary: string }[];
}

export interface GoalsIndexPageProps extends SharedPageProps {
    goals: GoalDto[];
    projects: { id: number; key: string; name: string; avatar_color: string }[];
    members: UserSummary[];
    linkableTargets: GoalLinkableTargetsDto;
    timeframes: string[];
    canCreate: boolean;
    project?: Project | null;
}

export interface GoalShowPageProps extends SharedPageProps {
    goal: GoalDto;
    ancestors: { id: number; title: string; level: GoalLevel }[];
    childGoals: GoalDto[];
    availableParents: { id: number; title: string; level: GoalLevel; timeframe: string }[];
    members: UserSummary[];
    linkableTargets: GoalLinkableTargetsDto;
}

// ============================================================================
// R4: Project Forms & Public Intake
// ============================================================================

export type FormChannel = 'internal' | 'public';
export type FormSubmissionRoute = 'backlog' | 'inbox';
export type FormFieldSource = 'standard' | 'custom';

export interface FormFieldConfig {
    show_when?: { field_key: string; equals: string } | null;
    id: string;
    source: FormFieldSource;
    field_key: string;
    custom_field_id?: number | null;
    label: string;
    help_text?: string | null;
    required: boolean;
    hidden: boolean;
    default_value?: unknown;
    order: number;
}

export interface ProjectFormDto {
    id: number;
    organization_id: number;
    project_id: number;
    created_by: number;
    default_reporter_id: number | null;
    issue_type_id: number;
    issue_type?: IssueTypeDto;
    title: string;
    description: string | null;
    slug: string;
    public_token: string;
    fields_config: FormFieldConfig[];
    allow_attachments: boolean;
    internal_enabled: boolean;
    public_enabled: boolean;
    route_to_inbox: boolean;
    is_active: boolean;
    allowed_email_domains?: string[];
    blueprint_id?: number | null;
    blueprint_launch_date_field?: string | null;
    branding_config?: Record<string, unknown>;
    branching_rules?: unknown[];
    confirmation_message: string | null;
    submission_count?: number;
    created_at: string;
    updated_at: string;
}

export interface FormSubmissionDto {
    id: number;
    organization_id: number;
    project_id: number;
    project_form_id: number;
    issue_id: number | null;
    issue_key?: string | null;
    submitted_by: number | null;
    channel: FormChannel;
    submitter_name: string | null;
    submitter_email: string | null;
    routed_to: FormSubmissionRoute;
    payload: Record<string, unknown>;
    attachment_count: number;
    created_at: string;
}

export type FormPerson = Pick<UserSummary, 'id' | 'name'>;

export interface ProjectFormsPageProps extends SharedPageProps {
    project: Project;
    forms: ProjectFormDto[];
    submissions: FormSubmissionDto[];
    issueTypes: IssueTypeDto[];
    priorities: PriorityDto[];
    users: FormPerson[];
    labels: LabelDto[];
    components: ComponentDto[];
    versions: VersionDto[];
    customFields: CustomFieldDto[];
    canAdminister: boolean;
    canCreateIssues: boolean;
}

export interface PublicFormSafeMetadata {
    priorities?: Pick<PriorityDto, 'id' | 'name' | 'slug' | 'color'>[];
    labels?: Pick<LabelDto, 'id' | 'name'>[];
    components?: Pick<ComponentDto, 'id' | 'name'>[];
    versions?: Pick<VersionDto, 'id' | 'name'>[];
    customFields?: Pick<CustomFieldDto, 'id' | 'name' | 'field_type' | 'description' | 'options'>[];
}

export interface PublicFormPageProps extends SharedPageProps {
    form: {
        id: number;
        title: string;
        description: string | null;
        allow_attachments: boolean;
        confirmation_message: string | null;
        fields_config: FormFieldConfig[];
    };
    project: {
        name: string;
        key: string;
        avatar_color: string;
    };
    issueType: {
        name: string;
        icon: string;
        color: string;
    };
    metadata: PublicFormSafeMetadata;
    submitUrl: string;
}

export interface InternalFormSubmitPageProps extends SharedPageProps {
    project: Project;
    form: ProjectFormDto;
    issueType: IssueTypeDto;
    metadata: PublicFormSafeMetadata & { users: FormPerson[] };
    submitUrl: string;
}
