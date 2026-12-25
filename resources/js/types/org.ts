import type { OrgRole, ProjectTemplate, UserSummary } from './auth';

export interface Organization {
    id: number;
    name: string;
    slug: string;
    icon_path: string | null;
    require_two_factor?: boolean;
    created_by: number;
    created_at: string;
    updated_at: string;
}

export interface MemberRow {
    id: number;
    user_id: number;
    name: string;
    email: string;
    avatar_url: string | null;
    job_title: string | null;
    role: OrgRole;
    joined_at: string;
    can_create_projects?: boolean;
    can_create_projects_direct?: boolean;
    can_create_projects_via_group?: boolean;
}

export interface GroupOptionRow {
    id: number;
    name: string;
    slug: string;
}

export type CreateProjectPermissionMode = 'admins_only' | 'selected' | 'all_members';

export interface OrgGlobalPermissionsDto {
    create_project_mode: CreateProjectPermissionMode;
    create_project_group_ids: number[];
    create_project_user_ids: number[];
}

export interface OrganizationInvitation {
    id: number;
    organization_id: number;
    email: string | null;
    role: OrgRole;
    is_link_invite: boolean;
    max_uses: number | null;
    use_count: number;
    expires_at: string;
    accepted_at: string | null;
    revoked_at: string | null;
    created_at: string;
}

export interface GroupMemberDto {
    id: number;
    user_id: number;
    name: string;
    email: string;
    avatar_url: string | null;
}

export interface GroupDto {
    id: number;
    name: string;
    slug: string;
    description: string | null;
    is_system: boolean;
    members: GroupMemberDto[];
}

export type TeamRole = 'lead' | 'member';

export interface TeamMemberDto {
    id: number;
    user_id: number;
    name: string;
    email: string;
    avatar_url: string | null;
    job_title: string | null;
    role: TeamRole;
}

export interface TeamSummaryDto {
    id: number;
    organization_id: number;
    name: string;
    handle: string;
    description: string | null;
    avatar_color: string;
    member_count: number;
    members: TeamMemberDto[];
}

export interface TeamDto {
    id: number;
    organization_id: number;
    name: string;
    handle: string;
    description: string | null;
    avatar_color: string;
}

export type GranteeType =
    | 'any_logged_in'
    | 'user'
    | 'group'
    | 'project_role'
    | 'project_lead'
    | 'reporter'
    | 'assignee';

export interface PermissionSchemeGrant {
    id: number;
    permission_scheme_id: number;
    permission: string;
    grantee_type: GranteeType;
    grantee_id: number | null;
}

export interface PermissionSchemeDto {
    id: number;
    organization_id: number;
    name: string;
    description: string | null;
    is_default: boolean;
    grants: PermissionSchemeGrant[];
}

export interface ProjectRole {
    id: number;
    organization_id: number;
    name: string;
    description: string | null;
    is_system: boolean;
}

export interface ProjectCategory {
    id: number;
    organization_id: number;
    name: string;
    description: string | null;
}

export interface NotificationSchemeRuleDto {
    id: number;
    notification_scheme_id: number;
    event_type: string;
    recipient_type: string;
    recipient_id: number | null;
    channel: 'in_app' | 'email' | 'both';
}

export interface NotificationSchemeDto {
    id: number;
    organization_id: number;
    name: string;
    description: string | null;
    is_default: boolean;
    rules: NotificationSchemeRuleDto[];
}

export type ProjectAccessLevel = 'open' | 'limited' | 'private';

export const BLUEPRINT_CATEGORIES = [
    'software',
    'service_management',
    'work_management',
    'product_management',
    'marketing',
    'human_resources',
    'finance',
    'design',
    'operations',
    'legal',
    'sales',
    'it',
    'facilities',
    'nonprofit',
    'personal',
    'custom',
] as const;

export type BlueprintCategory = (typeof BLUEPRINT_CATEGORIES)[number];

export interface BlueprintIssueTypeDto {
    name: string;
    slug: string;
    icon: string;
    color: string;
    hierarchy_level: number;
    is_subtask: boolean;
}

export interface BlueprintWorkflowStatusDto {
    name: string;
    slug: string;
    category: 'to_do' | 'in_progress' | 'done';
    is_initial: boolean;
}

export interface BlueprintWorkflowDto {
    name: string;
    statuses: BlueprintWorkflowStatusDto[];
    transitions_count: number;
}

export interface BlueprintBoardColumnDto {
    name: string;
    status_slugs: string[];
    min_wip: number | null;
    max_wip: number | null;
}

export interface BlueprintBoardDto {
    board_type: ProjectTemplate;
    columns: BlueprintBoardColumnDto[];
    quick_filters: string[];
}

export interface BlueprintCustomFieldDto {
    name: string;
    field_key: string;
    field_type: string;
    is_required: boolean;
}

export interface BlueprintAutomationPresetDto {
    name: string;
    description: string;
    trigger_type: string;
}

export interface ProjectTemplateBlueprintDto {
    key: string;
    category: BlueprintCategory;
    extra_categories: BlueprintCategory[];
    is_custom: boolean;
    custom_template_id: number | null;
    name_key: string;
    description_key: string;
    display_name: string;
    display_description: string;
    icon: string;
    color: string;
    base_template: ProjectTemplate;
    enabled_views: string[];
    issue_types: BlueprintIssueTypeDto[];
    workflow: BlueprintWorkflowDto;
    board: BlueprintBoardDto;
    custom_fields: BlueprintCustomFieldDto[];
    automation_presets: BlueprintAutomationPresetDto[];
    sample_issue_count: number;
}

export interface ProjectViewConfig {
    labels?: Record<string, string>;
    hidden_views?: string[];
    tab_order?: string[];
}

export interface ProjectTeamMiniDto {
    id: number;
    name: string;
    handle: string;
    avatar_color: string;
    member_count: number;
}

export interface ProjectContextProp {
    preferences?: import('@/hooks/useProjectPreferences').ProjectPreferences;
    projectId: number;
    isStarred: boolean;
    canAdminister: boolean;
    contributingTeams: ProjectTeamMiniDto[];
}

export interface ProjectTeamsResponse {
    contributingTeams: TeamSummaryDto[];
    availableTeams: TeamSummaryDto[];
}

export interface ProjectShortcut {
    id: number;
    organization_id: number;
    project_id: number;
    name: string;
    url: string;
    description: string | null;
    icon: string;
    position: number;
    created_by: number | null;
    created_at: string;
    updated_at: string;
}

export interface ProjectShareGroupDto {
    id: number;
    name: string;
    slug: string;
    is_system: boolean;
}

export interface ProjectShareData {
    access_level: ProjectAccessLevel;
    can_administer: boolean;
    roles: ProjectRole[];
    groups: ProjectShareGroupDto[];
    users: UserSummary[];
    role_assignments: RoleAssignmentDto[];
}

export type ProjectFeedbackCategory = 'bug' | 'improvement' | 'other';

export interface ProjectFeedbackDto {
    id: number;
    organization_id: number;
    project_id: number;
    user_id: number;
    category: ProjectFeedbackCategory | (string & {});
    rating: number | null;
    message: string;
    page_url: string | null;
    created_at: string;
    updated_at: string;
}

export interface ProjectFeatureFlags {
    sprints?: boolean;
    estimation?: boolean;
    estimation_unit?: 'story_points' | 'time' | 'tshirt';
    standups?: boolean;
    disabled_custom_field_ids?: number[];
    [key: string]: unknown;
}

export interface WorkTypeSettingEntry {
    description_fields?: string[];
    context_fields?: string[];
    hidden_fields?: string[];
    restricted_role_ids?: number[];
}

export interface ProjectAccessRequestDto {
    id: number;
    user_id: number;
    user_name: string;
    user_email: string;
    requested_role_id: number | null;
    requested_role_name: string | null;
    message: string | null;
    status: 'pending' | 'approved' | 'denied';
    created_at: string;
    reviewed_at: string | null;
}

export interface ProjectEmailAuditLogDto {
    id: number;
    organization_id: number;
    project_id: number;
    issue_id: number | null;
    issue_key: string | null;
    recipient_user_id: number | null;
    recipient_name: string;
    recipient_email: string;
    event_type: string;
    status: 'sent' | 'actionable' | 'blocked' | 'non_actionable' | 'bounced' | 'deferred';
    details: string;
    created_at: string;
}

export interface ProjectCustomFieldDto {
    id: number;
    name: string;
    field_key: string;
    field_type: string;
    description: string | null;
    is_computed: boolean;
    enabled_in_project: boolean;
    is_global: boolean;
}

export interface ProjectCustomFilterDto {
    id: number;
    board_id: number;
    name: string;
    description: string | null;
    filter_spec: Record<string, unknown>;
    jql: string | null;
    position: number;
}

export interface ProjectGovernanceBundleDto {
    id: number;
    name: string;
    description: string | null;
    version: number;
    bundle_config: Record<string, unknown>;
    last_sync_status: string | null;
    last_synced_at: string | null;
}

export interface ProjectAutomationRuleSummaryDto {
    id: number;
    name: string;
    description: string | null;
    is_enabled: boolean;
    trigger_type: string;
    last_triggered_at: string | null;
}

export interface ProjectAutomationRunSummaryDto {
    id: number;
    automation_rule_id: number;
    rule_name: string;
    status: string;
    duration_ms: number | null;
    error_message: string | null;
    started_at: string;
}

export interface ProjectWorkflowSummaryDto {
    id: number;
    name: string;
    description: string | null;
    is_default: boolean;
}

export interface ProjectInstalledAppDto {
    id: number;
    plugin_id: string;
    display_name: string;
    category: string;
    enabled: boolean;
    project_scoped: boolean;
}

export interface ProjectDevIntegrationDto {
    id: number;
    provider: string;
    name: string;
    repo_filter: string | null;
    is_active: boolean;
}

export interface Project {
    id: number;
    organization_id: number;
    parent_project_id?: number | null;
    inherit_members?: boolean;
    key: string;
    name: string;
    description: string | null;
    template: ProjectTemplate;
    blueprint_key?: string | null;
    access_level?: ProjectAccessLevel;
    enabled_views?: string[];
    background?: string | null;
    view_config?: ProjectViewConfig;
    feature_flags?: ProjectFeatureFlags;
    work_type_settings?: Record<string, WorkTypeSettingEntry>;
    lead_id: number | null;
    default_assignee: 'unassigned' | 'project_lead';
    avatar_color: string;
    avatar_path?: string | null;
    avatar_url?: string | null;
    permission_scheme_id: number;
    category_id: number | null;
    notification_scheme_id: number | null;
    workflow_scheme_id?: number | null;
    field_screen_scheme_id?: number | null;
    issue_security_scheme_id?: number | null;
    issue_type_ids?: number[] | null;
    issue_counter: number;
    archived_at: string | null;
}

export interface ProjectListItem {
    id: number;
    parent_project_id?: number | null;
    inherit_members?: boolean;
    key: string;
    name: string;
    description: string | null;
    template: ProjectTemplate;
    blueprint_key?: string | null;
    access_level?: ProjectAccessLevel;
    enabled_views?: string[];
    background?: string | null;
    view_config?: ProjectViewConfig;
    avatar_color: string;
    avatar_url?: string | null;
    lead_name: string | null;
    category_name: string | null;
    permission_scheme_id: number;
    notification_scheme_id: number | null;
    archived_at: string | null;
}

export interface RoleAssignmentDto {
    id: number;
    project_role_id: number;
    role_name: string;
    subject_type: 'user' | 'group';
    subject_id: number;
    subject_label: string;
}

export interface ActiveSessionRow {
    id: string;
    ip_address: string | null;
    user_agent: string | null;
    last_activity: string;
    is_current?: boolean;
}

export interface PersonalApiToken {
    id: number;
    name: string;
    token_prefix: string;
    scopes: string[];
    project_ids?: number[] | null;
    mcp_tools?: string[] | null;
    last_used_at: string | null;
    expires_at: string | null;
    disabled_at: string | null;
    created_at: string;
}

export interface AssistantTool {
    name: string;
    /** Every permission the tool needs, separated by spaces. */
    scope: string;
    group: 'issues' | 'planning' | 'docs' | 'review' | 'goals' | 'admin';
    everyday: boolean;
}

export interface TwoFactorStatusDto {
    enabled: boolean;
    pending_confirmation: boolean;
    confirmed_at: string | null;
    recovery_codes_remaining: number;
    required_by_org: boolean;
}

export interface TokenScopeProjectOption {
    id: number;
    key: string;
    name: string;
    organization_id: number;
}
