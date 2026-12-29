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
    is_suspended?: boolean;
    two_factor_enabled?: boolean;
    two_factor_confirmed_at?: string | null;
    work_hours_config?: {
        enabled?: boolean;
        start_hour?: number;
        end_hour?: number;
        days?: number[];
    };
    ooo_until?: string | null;
    ooo_message?: string | null;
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

export type SocialProviderName = 'google' | 'microsoft' | 'github';

export interface SocialProviderState {
    enabled: boolean;
    mode: 'live' | 'disabled';
    tenant?: 'common' | 'organizations' | 'consumers' | 'single_tenant';
}

export interface OAuthProviders {
    google: boolean;
    github: boolean;
    microsoft: boolean;
    providers?: {
        google: SocialProviderState;
        microsoft: SocialProviderState;
        github: SocialProviderState;
    };
}

export interface ConnectedSocialAccountDto {
    provider: string;
    email: string | null;
    nickname: string | null;
    tenant_id: string | null;
    account_type: string | null;
    last_login_at: string | null;
    created_at: string;
}

export interface SystemSocialProviderDto {
    provider: SocialProviderName;
    enabled: boolean;
    client_id: string | null;
    has_client_secret: boolean;
    redirect_uri: string | null;
    default_callback_url: string;
    tenant: string | null;
    allowed_domains: string[];
    allowed_tenants: string[];
    trusted_tenants: string[];
    enterprise_url: string | null;
    effective_mode: 'live' | 'disabled';
    credential_source: 'database' | 'env' | 'none';
    env_configured: boolean;
}

export interface SharedAuth {
    user: UserSummary | null;
    activeOrganization: OrgSummary | null;
    organizations: OrgSummary[];
    unreadNotificationsCount: number;
    disabledOrganizationsCount: number;
    isGuest?: boolean;
}

export interface SystemBrandingProps {
    appName: string;
    tagline: string | null;
    logoLightUrl: string | null;
    logoDarkUrl: string | null;
    logoMarkUrl: string | null;
    faviconUrl: string | null;
    brandAccentColor: string | null;
    loginWelcomeMessage: string | null;
    showPoweredBy: boolean;
    supportUrl: string | null;
    supportEmail: string | null;
    termsUrl: string | null;
    privacyUrl: string | null;
    defaultTimezone: string;
    defaultWeekStart: 'monday' | 'sunday';
    allowPublicRegistration: boolean;
    allowPasswordLogin: boolean;
    maintenanceMode: boolean;
    maintenanceMessage: string | null;
}

export interface SystemAnnouncementProps {
    enabled: boolean;
    level: 'info' | 'warning' | 'danger';
    message: string | null;
    linkUrl: string | null;
    linkLabel: string | null;
    dismissible: boolean;
}

export interface SharedPageProps {
    appName: string;
    /** Optional modules this installation turned on; see `OPTIONAL_MODULES`. */
    enabledModules?: string[];
    guidesUrl?: string;
    systemBranding?: SystemBrandingProps;
    systemAnnouncement?: SystemAnnouncementProps;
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
