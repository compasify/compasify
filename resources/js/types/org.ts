import type { OrgRole, ProjectTemplate } from './auth';

export interface Organization {
    id: number;
    name: string;
    slug: string;
    icon_path: string | null;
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

export interface Project {
    id: number;
    organization_id: number;
    key: string;
    name: string;
    description: string | null;
    template: ProjectTemplate;
    lead_id: number | null;
    default_assignee: 'unassigned' | 'project_lead';
    avatar_color: string;
    permission_scheme_id: number;
    category_id: number | null;
    notification_scheme_id: number | null;
    workflow_scheme_id?: number | null;
    field_screen_scheme_id?: number | null;
    issue_security_scheme_id?: number | null;
    issue_counter: number;
    archived_at: string | null;
}

export interface ProjectListItem {
    id: number;
    key: string;
    name: string;
    description: string | null;
    template: ProjectTemplate;
    avatar_color: string;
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
}

export interface PersonalApiToken {
    id: number;
    name: string;
    token_prefix: string;
    scopes: string[];
    last_used_at: string | null;
    expires_at: string | null;
    created_at: string;
}
