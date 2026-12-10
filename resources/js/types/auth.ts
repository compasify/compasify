export type Locale = 'en' | 'vi';
export type ThemeMode = 'light' | 'dark' | 'system';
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
    email_verified_at: string | null;
    active_organization_id: number | null;
    has_password: boolean;
    provider: string | null;
}

export interface OrgSummary {
    id: number;
    name: string;
    slug: string;
    role: OrgRole;
}

export interface NavProject {
    id: number;
    key: string;
    name: string;
    template: ProjectTemplate;
    avatar_color: string;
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
    status: string | null;
    oauthProviders: OAuthProviders;
    auth: SharedAuth;
    navProjects: NavProject[];
    errors: Record<string, string>;
    [key: string]: unknown;
}
