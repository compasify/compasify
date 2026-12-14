import type { UiSlotPayload } from './integrations';
import type { ProjectContextProp } from './org';

export type Locale = 'en' | 'vi';
export type ThemeMode = 'light' | 'dark' | 'system';
export type DensityMode = 'comfortable' | 'compact';
export type OrgRole = 'owner' | 'admin' | 'member';
export type ProjectTemplate = 'scrum' | 'kanban';

export interface UserSummary {
    id: number;
    name: string;
    email: string;
    avatar_url: string | null;
    job_title: string | null;
    department: string | null;
    timezone: string;
    locale: Locale;
    theme: ThemeMode;
    ui_density?: DensityMode;
    email_verified_at: string | null;
    active_organization_id: number | null;
    has_password: boolean;
    provider: string | null;
    auth_source?: string;
    is_super_admin?: boolean;
    two_factor_enabled?: boolean;
    two_factor_confirmed_at?: string | null;
}

export interface OrgSummary {
    id: number;
    name: string;
    slug: string;
    role: OrgRole;
    icon_url?: string | null;
}

export interface NavProject {
    id: number;
    key: string;
    name: string;
    template: ProjectTemplate;
    avatar_color: string;
    avatar_url?: string | null;
    blueprint_key?: string | null;
    enabled_views?: string[];
    is_starred?: boolean;
}

export type OnboardingStepKey =
    | 'create_org'
    | 'create_project'
    | 'create_issue'
    | 'invite_teammate'
    | 'customize_board';

export interface OnboardingItemDto {
    key: OnboardingStepKey;
    completed: boolean;
    href: string;
}

export interface OnboardingProp {
    dismissed: boolean;
    completedCount: number;
    totalCount: number;
    items: OnboardingItemDto[];
}

export interface OAuthProviders {
    google: boolean;
    github: boolean;
    microsoft: boolean;
    stubMode: boolean;
}

export interface SharedAuth {
    user: UserSummary | null;
    activeOrganization: OrgSummary | null;
    organizations: OrgSummary[];
    unreadNotificationsCount: number;
}

export interface SharedPageProps {
    appName: string;
    locale: Locale;
    theme: ThemeMode;
    uiDensity?: DensityMode;
    canAccessAdmin?: boolean;
    canCreateProject: boolean;
    needsSetup?: boolean;
    onboarding?: OnboardingProp | null;
    status: string | null;
    oauthProviders: OAuthProviders;
    auth: SharedAuth;
    navProjects: NavProject[];
    starredProjectIds?: number[];
    projectContext?: ProjectContextProp | null;
    pluginSidebarTabs?: UiSlotPayload[];
    errors: Record<string, string>;
    [key: string]: unknown;
}
