import { Head, Link } from '@inertiajs/react';
import { Building2, ExternalLink, FolderKanban, Layers, Plus, Search, Users } from 'lucide-react';
import { type ReactNode, useEffect, useMemo, useState } from 'react';
import { StatTile } from '@/components/admin/StatTile';
import { CreateOrganizationDialog } from '@/components/organizations/CreateOrganizationDialog';
import {
    OrganizationLifecycleActions,
    OrganizationStatusBadge,
} from '@/components/organizations/OrganizationLifecycleActions';
import {
    SettingsCard,
    SettingsEmpty,
    SettingsRow,
    SettingsRows,
    SettingsTable,
} from '@/components/settings/SettingsPrimitives';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { type TranslationKey, useTranslation } from '@/i18n';
import { type SystemOverviewTab, SystemSettingsLayout } from '@/layouts/SystemSettingsLayout';

interface SystemOverviewSummary {
    organizations_count: number;
    projects_count: number;
    archived_projects_count: number;
    users_count: number;
    suspended_users_count: number;
    super_admins_count: number;
    groups_count: number;
    issues_count: number;
}

interface SystemOrgRow {
    id: number;
    name: string;
    slug: string;
    require_two_factor: boolean;
    members_count: number;
    projects_count: number;
    disabled_at: string | null;
    deletion_due_at: string | null;
    created_at: string;
}

interface SystemProjectRow {
    id: number;
    key: string;
    name: string;
    organization_id: number;
    organization_name: string;
    template: string;
    access_level: string;
    issue_counter: number;
    archived_at: string | null;
    created_at: string;
}

interface SystemUserRow {
    id: number;
    name: string;
    email: string;
    is_super_admin: boolean;
    email_verified: boolean;
    two_factor_enabled: boolean;
    suspended_at: string | null;
    auth_source: string;
    organizations_count: number;
    created_at: string;
}

interface SystemGroupRow {
    id: number;
    name: string;
    slug: string;
    organization_id: number;
    organization_name: string;
    is_system: boolean;
    members_count: number;
    created_at: string;
}

const VALID_TABS = new Set<SystemOverviewTab>(['dashboard', 'organizations', 'projects', 'users', 'groups']);

function getInitialTab(): SystemOverviewTab {
    if (typeof window === 'undefined') return 'dashboard';
    const param = new URLSearchParams(window.location.search).get('tab') as SystemOverviewTab | null;
    return param && VALID_TABS.has(param) ? param : 'dashboard';
}

function formatDate(raw: string): string {
    const parsed = new Date(raw);
    if (Number.isNaN(parsed.getTime())) return raw.slice(0, 10);
    return parsed.toLocaleDateString();
}

const AUTH_SOURCES: Record<string, TranslationKey> = {
    local: 'systemSettings.overview.authSources.local',
    social: 'systemSettings.overview.authSources.social',
    oidc: 'systemSettings.overview.authSources.oidc',
    ldap: 'systemSettings.overview.authSources.ldap',
    agent: 'systemSettings.overview.authSources.agent',
    historical: 'systemSettings.overview.authSources.historical',
};

const TEMPLATES: Record<string, TranslationKey> = { scrum: 'projects.scrum', kanban: 'projects.kanban' };

function RecordsTable({ headings, empty, children }: { headings: string[]; empty: boolean; children: ReactNode }) {
    const { t } = useTranslation();
    if (empty) return <SettingsEmpty>{t('orgAdmin.overview.emptyState')}</SettingsEmpty>;
    return (
        <SettingsTable className="[&_table]:min-w-[40rem]">
            <table>
                <thead>
                    <tr>
                        {headings.map((heading) => (
                            <th key={heading}>{heading}</th>
                        ))}
                    </tr>
                </thead>
                <tbody>{children}</tbody>
            </table>
        </SettingsTable>
    );
}

export default function SystemOverview({
    summary,
    organizations,
    deletionGraceDays,
    projects,
    users,
    groups,
}: {
    summary: SystemOverviewSummary;
    organizations: SystemOrgRow[];
    deletionGraceDays: number;
    projects: SystemProjectRow[];
    users: SystemUserRow[];
    groups: SystemGroupRow[];
}) {
    const { t } = useTranslation();
    const [activeTab, setActiveTab] = useState<SystemOverviewTab>(getInitialTab);
    const [search, setSearch] = useState('');
    const [creating, setCreating] = useState(false);

    useEffect(() => {
        function handlePopState() {
            setActiveTab(getInitialTab());
        }
        window.addEventListener('popstate', handlePopState);
        return () => window.removeEventListener('popstate', handlePopState);
    }, []);

    function selectTab(tab: SystemOverviewTab) {
        setActiveTab(tab);
        setSearch('');
        if (typeof window !== 'undefined') {
            const url = new URL(window.location.href);
            url.searchParams.set('tab', tab);
            window.history.replaceState(window.history.state, '', url.toString());
        }
    }

    const q = search.trim().toLowerCase();

    const filteredOrgs = useMemo(
        () =>
            q
                ? organizations.filter((o) => o.name.toLowerCase().includes(q) || o.slug.toLowerCase().includes(q))
                : organizations,
        [organizations, q],
    );

    const filteredProjects = useMemo(
        () =>
            q
                ? projects.filter(
                      (p) =>
                          p.name.toLowerCase().includes(q) ||
                          p.key.toLowerCase().includes(q) ||
                          p.organization_name.toLowerCase().includes(q),
                  )
                : projects,
        [projects, q],
    );

    const filteredUsers = useMemo(
        () => (q ? users.filter((u) => u.name.toLowerCase().includes(q) || u.email.toLowerCase().includes(q)) : users),
        [users, q],
    );

    const filteredGroups = useMemo(
        () =>
            q
                ? groups.filter(
                      (g) =>
                          g.name.toLowerCase().includes(q) ||
                          g.slug.toLowerCase().includes(q) ||
                          g.organization_name.toLowerCase().includes(q),
                  )
                : groups,
        [groups, q],
    );

    const tabTitles: Record<SystemOverviewTab, { title: string; subtitle: string }> = {
        dashboard: {
            title: t('orgAdmin.overview.systemTitle'),
            subtitle: t('orgAdmin.overview.systemSubtitle'),
        },
        organizations: {
            title: t('orgAdmin.overview.organizations'),
            subtitle: `${summary.organizations_count} ${t('orgAdmin.overview.totalOrganizations').toLowerCase()}`,
        },
        projects: {
            title: t('orgAdmin.overview.projects'),
            subtitle: `${summary.projects_count} ${t('orgAdmin.overview.totalProjects').toLowerCase()}`,
        },
        users: {
            title: t('orgAdmin.overview.users'),
            subtitle: `${summary.users_count} ${t('orgAdmin.overview.totalUsers').toLowerCase()}`,
        },
        groups: {
            title: t('orgAdmin.overview.groups'),
            subtitle: `${summary.groups_count} ${t('orgAdmin.overview.totalGroups').toLowerCase()}`,
        },
    };

    const currentHeader = tabTitles[activeTab];

    return (
        <SystemSettingsLayout
            activeSection="overview"
            activeOverviewTab={activeTab}
            onSelectOverviewTab={selectTab}
            title={currentHeader.title}
            subtitle={currentHeader.subtitle}
        >
            <Head title={`${currentHeader.title} — ${t('nav.systemSettings')}`} />

            {activeTab === 'dashboard' && (
                <div className="space-y-6" data-testid="system-overview-dashboard">
                    <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
                        <StatTile
                            icon={Building2}
                            label={t('orgAdmin.overview.totalOrganizations')}
                            value={summary.organizations_count}
                            hint={`${summary.groups_count} ${t('orgAdmin.overview.totalGroups').toLowerCase()}`}
                            onClick={() => selectTab('organizations')}
                        />
                        <StatTile
                            icon={FolderKanban}
                            label={t('orgAdmin.overview.totalProjects')}
                            value={summary.projects_count}
                            hint={t('orgAdmin.overview.archivedCount', { count: summary.archived_projects_count })}
                            onClick={() => selectTab('projects')}
                        />
                        <StatTile
                            icon={Users}
                            label={t('orgAdmin.overview.totalUsers')}
                            value={summary.users_count}
                            hint={`${t('orgAdmin.overview.superAdminCount', { count: summary.super_admins_count })} · ${t('orgAdmin.overview.suspendedCount', { count: summary.suspended_users_count })}`}
                            onClick={() => selectTab('users')}
                        />
                        <StatTile
                            icon={Layers}
                            label={t('orgAdmin.overview.totalIssues')}
                            value={summary.issues_count}
                        />
                    </div>

                    <div className="grid items-start gap-6 lg:grid-cols-2">
                        <SettingsCard
                            title={t('orgAdmin.overview.recentOrganizations')}
                            action={
                                <Button
                                    type="button"
                                    size="sm"
                                    variant="ghost"
                                    onClick={() => selectTab('organizations')}
                                >
                                    {t('orgAdmin.overview.viewAll')}
                                </Button>
                            }
                        >
                            {organizations.length === 0 ? (
                                <SettingsEmpty>{t('orgAdmin.overview.emptyState')}</SettingsEmpty>
                            ) : (
                                <SettingsRows>
                                    {organizations.slice(0, 5).map((org) => (
                                        <SettingsRow
                                            key={org.id}
                                            title={org.name}
                                            description={<span className="font-mono">/{org.slug}</span>}
                                            actions={
                                                <span className="text-xs text-[var(--text-muted)]">
                                                    {t('systemSettings.overview.membersCount', {
                                                        count: org.members_count,
                                                    })}{' '}
                                                    ·{' '}
                                                    {t('systemSettings.overview.projectsCount', {
                                                        count: org.projects_count,
                                                    })}
                                                </span>
                                            }
                                        />
                                    ))}
                                </SettingsRows>
                            )}
                        </SettingsCard>

                        <SettingsCard
                            title={t('orgAdmin.overview.recentUsers')}
                            action={
                                <Button type="button" size="sm" variant="ghost" onClick={() => selectTab('users')}>
                                    {t('orgAdmin.overview.viewAll')}
                                </Button>
                            }
                        >
                            {users.length === 0 ? (
                                <SettingsEmpty>{t('orgAdmin.overview.emptyState')}</SettingsEmpty>
                            ) : (
                                <SettingsRows>
                                    {users.slice(0, 5).map((u) => (
                                        <SettingsRow
                                            key={u.id}
                                            title={u.name}
                                            meta={
                                                <>
                                                    {u.is_super_admin && (
                                                        <Badge variant="primary">
                                                            {t('orgAdmin.overview.superAdmin')}
                                                        </Badge>
                                                    )}
                                                    {u.suspended_at && (
                                                        <Badge variant="danger">
                                                            {t('orgAdmin.overview.suspended')}
                                                        </Badge>
                                                    )}
                                                </>
                                            }
                                            description={u.email}
                                        />
                                    ))}
                                </SettingsRows>
                            )}
                        </SettingsCard>
                    </div>
                </div>
            )}

            {activeTab !== 'dashboard' && (
                <SettingsCard>
                    <div className="flex flex-wrap items-center justify-between gap-3 px-5 py-4">
                        <div className="relative w-full max-w-sm">
                            <Search className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-[var(--text-muted)]" />
                            <Input
                                value={search}
                                onChange={(e) => setSearch(e.target.value)}
                                placeholder={t('orgAdmin.overview.searchPlaceholder')}
                                aria-label={t('orgAdmin.overview.searchPlaceholder')}
                                className="pl-9"
                            />
                        </div>
                        {activeTab === 'organizations' && (
                            <Button type="button" size="sm" onClick={() => setCreating(true)}>
                                <Plus className="h-4 w-4" />
                                {t('nav.createOrg')}
                            </Button>
                        )}
                    </div>

                    {activeTab === 'organizations' && (
                        <RecordsTable
                            empty={filteredOrgs.length === 0}
                            headings={[
                                t('systemSettings.overview.organization'),
                                t('systemSettings.overview.slug'),
                                t('orgAdmin.overview.members'),
                                t('orgAdmin.overview.projects'),
                                t('systemSettings.overview.security'),
                                t('systemSettings.overview.created'),
                                t('systemSettings.overview.actions'),
                            ]}
                        >
                            {filteredOrgs.map((org) => (
                                <tr key={org.id}>
                                    <td className="font-medium">
                                        <div className="flex flex-wrap items-center gap-2">
                                            <span className="wrap-anywhere">{org.name}</span>
                                            <OrganizationStatusBadge organization={org} />
                                        </div>
                                    </td>
                                    <td className="font-mono text-xs text-[var(--text-muted)]">/{org.slug}</td>
                                    <td>{org.members_count}</td>
                                    <td>{org.projects_count}</td>
                                    <td>
                                        {org.require_two_factor ? (
                                            <Badge variant="success">{t('orgAdmin.overview.twoFactorRequired')}</Badge>
                                        ) : (
                                            <span className="text-xs text-[var(--text-muted)]">—</span>
                                        )}
                                    </td>
                                    <td className="text-xs whitespace-nowrap text-[var(--text-muted)]">
                                        {formatDate(org.created_at)}
                                    </td>
                                    <td>
                                        <OrganizationLifecycleActions
                                            organization={org}
                                            graceDays={deletionGraceDays}
                                        />
                                    </td>
                                </tr>
                            ))}
                        </RecordsTable>
                    )}

                    {activeTab === 'projects' && (
                        <RecordsTable
                            empty={filteredProjects.length === 0}
                            headings={[
                                t('systemSettings.overview.key'),
                                t('systemSettings.overview.project'),
                                t('systemSettings.overview.organization'),
                                t('projects.templateLabel'),
                                t('orgAdmin.overview.totalIssues'),
                                t('systemSettings.overview.status'),
                                t('systemSettings.overview.actions'),
                            ]}
                        >
                            {filteredProjects.map((p) => (
                                <tr key={p.id}>
                                    <td className="font-mono text-xs font-semibold text-[var(--accent-fg)]">{p.key}</td>
                                    <td className="font-medium">{p.name}</td>
                                    <td className="text-xs text-[var(--text-secondary)]">{p.organization_name}</td>
                                    <td className="text-xs text-[var(--text-secondary)]">
                                        {TEMPLATES[p.template] ? t(TEMPLATES[p.template]) : p.template}
                                    </td>
                                    <td>{p.issue_counter}</td>
                                    <td>
                                        {p.archived_at ? (
                                            <Badge variant="warning">{t('orgAdmin.overview.archived')}</Badge>
                                        ) : (
                                            <span className="text-xs text-[var(--text-secondary)]">
                                                {t('orgAdmin.overview.active')}
                                            </span>
                                        )}
                                    </td>
                                    <td>
                                        <Link
                                            href={`/projects/${p.id}/issues`}
                                            className="inline-flex items-center gap-1 py-1.5 text-xs font-medium text-[var(--accent-fg)] hover:underline"
                                        >
                                            <span>{t('orgAdmin.overview.openProject')}</span>
                                            <ExternalLink className="size-3" />
                                        </Link>
                                    </td>
                                </tr>
                            ))}
                        </RecordsTable>
                    )}

                    {activeTab === 'users' && (
                        <RecordsTable
                            empty={filteredUsers.length === 0}
                            headings={[
                                t('systemSettings.overview.user'),
                                t('systemSettings.overview.status'),
                                t('systemSettings.overview.signIn'),
                                t('orgAdmin.overview.organizations'),
                                t('systemSettings.overview.created'),
                            ]}
                        >
                            {filteredUsers.map((u) => (
                                <tr key={u.id}>
                                    <td>
                                        <p className="font-medium">{u.name}</p>
                                        <p className="text-xs text-[var(--text-muted)]">{u.email}</p>
                                    </td>
                                    <td>
                                        <div className="flex flex-wrap items-center gap-1.5">
                                            {u.suspended_at ? (
                                                <Badge variant="danger">{t('orgAdmin.overview.suspended')}</Badge>
                                            ) : (
                                                <span className="text-xs text-[var(--text-secondary)]">
                                                    {t('orgAdmin.overview.active')}
                                                </span>
                                            )}
                                            {u.is_super_admin && (
                                                <Badge variant="primary">{t('orgAdmin.overview.superAdmin')}</Badge>
                                            )}
                                            {u.two_factor_enabled && (
                                                <Badge variant="outline">
                                                    {t('orgAdmin.overview.twoFactorEnabled')}
                                                </Badge>
                                            )}
                                        </div>
                                    </td>
                                    <td className="text-xs text-[var(--text-secondary)]">
                                        {AUTH_SOURCES[u.auth_source] ? t(AUTH_SOURCES[u.auth_source]) : u.auth_source}
                                    </td>
                                    <td>{u.organizations_count}</td>
                                    <td className="text-xs whitespace-nowrap text-[var(--text-muted)]">
                                        {formatDate(u.created_at)}
                                    </td>
                                </tr>
                            ))}
                        </RecordsTable>
                    )}

                    {activeTab === 'groups' && (
                        <RecordsTable
                            empty={filteredGroups.length === 0}
                            headings={[
                                t('systemSettings.overview.group'),
                                t('systemSettings.overview.organization'),
                                t('orgAdmin.overview.members'),
                                t('systemSettings.overview.type'),
                                t('systemSettings.overview.created'),
                            ]}
                        >
                            {filteredGroups.map((g) => (
                                <tr key={g.id}>
                                    <td>
                                        <p className="font-medium">{g.name}</p>
                                        <p className="font-mono text-xs text-[var(--text-muted)]">{g.slug}</p>
                                    </td>
                                    <td className="text-xs text-[var(--text-secondary)]">{g.organization_name}</td>
                                    <td>{g.members_count}</td>
                                    <td className="text-xs text-[var(--text-secondary)]">
                                        {g.is_system
                                            ? t('orgAdmin.overview.systemGroup')
                                            : t('systemSettings.overview.customGroup')}
                                    </td>
                                    <td className="text-xs whitespace-nowrap text-[var(--text-muted)]">
                                        {formatDate(g.created_at)}
                                    </td>
                                </tr>
                            ))}
                        </RecordsTable>
                    )}
                </SettingsCard>
            )}

            <CreateOrganizationDialog open={creating} onOpenChange={setCreating} />
        </SystemSettingsLayout>
    );
}
