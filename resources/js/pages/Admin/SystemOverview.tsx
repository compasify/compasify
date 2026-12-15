import { Head, Link } from '@inertiajs/react';
import {
    Building2,
    CheckCircle2,
    ExternalLink,
    FolderKanban,
    Layers,
    Search,
    ShieldCheck,
    Users,
    UsersRound,
} from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { useTranslation } from '@/i18n';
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

export default function SystemOverview({
    summary,
    organizations,
    projects,
    users,
    groups,
}: {
    summary: SystemOverviewSummary;
    organizations: SystemOrgRow[];
    projects: SystemProjectRow[];
    users: SystemUserRow[];
    groups: SystemGroupRow[];
}) {
    const { t } = useTranslation();
    const [activeTab, setActiveTab] = useState<SystemOverviewTab>(getInitialTab);
    const [search, setSearch] = useState('');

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
            maxWidth="max-w-6xl"
        >
            <Head title={`${currentHeader.title} — ${t('nav.systemSettings')}`} />

            {activeTab === 'dashboard' && (
                <div className="space-y-6" data-testid="system-overview-dashboard">
                    <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
                        <button
                            type="button"
                            onClick={() => selectTab('organizations')}
                            className="rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-4 text-left transition-colors hover:border-[var(--accent-primary)]/50 cursor-pointer"
                        >
                            <div className="flex items-center justify-between text-xs font-medium text-[var(--text-muted)]">
                                <span>{t('orgAdmin.overview.totalOrganizations')}</span>
                                <Building2 className="size-4 text-[var(--accent-fg)]" />
                            </div>
                            <p className="mt-2 text-2xl font-bold text-[var(--text-primary)]">
                                {summary.organizations_count}
                            </p>
                            <p className="mt-1 text-[11px] text-[var(--text-muted)]">
                                {summary.groups_count} {t('orgAdmin.overview.totalGroups').toLowerCase()}
                            </p>
                        </button>

                        <button
                            type="button"
                            onClick={() => selectTab('projects')}
                            className="rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-4 text-left transition-colors hover:border-[var(--accent-primary)]/50 cursor-pointer"
                        >
                            <div className="flex items-center justify-between text-xs font-medium text-[var(--text-muted)]">
                                <span>{t('orgAdmin.overview.totalProjects')}</span>
                                <FolderKanban className="size-4 text-[var(--accent-fg)]" />
                            </div>
                            <p className="mt-2 text-2xl font-bold text-[var(--text-primary)]">
                                {summary.projects_count}
                            </p>
                            <p className="mt-1 text-[11px] text-[var(--text-muted)]">
                                {t('orgAdmin.overview.archivedCount').replace(
                                    '{count}',
                                    String(summary.archived_projects_count),
                                )}
                            </p>
                        </button>

                        <button
                            type="button"
                            onClick={() => selectTab('users')}
                            className="rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-4 text-left transition-colors hover:border-[var(--accent-primary)]/50 cursor-pointer"
                        >
                            <div className="flex items-center justify-between text-xs font-medium text-[var(--text-muted)]">
                                <span>{t('orgAdmin.overview.totalUsers')}</span>
                                <Users className="size-4 text-[var(--accent-fg)]" />
                            </div>
                            <p className="mt-2 text-2xl font-bold text-[var(--text-primary)]">{summary.users_count}</p>
                            <p className="mt-1 text-[11px] text-[var(--text-muted)]">
                                {t('orgAdmin.overview.superAdminCount').replace(
                                    '{count}',
                                    String(summary.super_admins_count),
                                )}{' '}
                                ·{' '}
                                {t('orgAdmin.overview.suspendedCount').replace(
                                    '{count}',
                                    String(summary.suspended_users_count),
                                )}
                            </p>
                        </button>

                        <div className="rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-4">
                            <div className="flex items-center justify-between text-xs font-medium text-[var(--text-muted)]">
                                <span>{t('orgAdmin.overview.totalIssues')}</span>
                                <Layers className="size-4 text-[var(--accent-fg)]" />
                            </div>
                            <p className="mt-2 text-2xl font-bold text-[var(--text-primary)]">{summary.issues_count}</p>
                            <p className="mt-1 text-[11px] text-[var(--text-muted)]">
                                {summary.groups_count} {t('orgAdmin.overview.totalGroups').toLowerCase()}
                            </p>
                        </div>
                    </div>

                    <div className="grid gap-6 lg:grid-cols-2">
                        <Card>
                            <CardHeader className="flex flex-row items-center justify-between">
                                <CardTitle className="flex items-center gap-2 text-sm">
                                    <Building2 className="size-4 text-[var(--accent-fg)]" />
                                    <span>{t('orgAdmin.overview.recentOrganizations')}</span>
                                </CardTitle>
                                <Button
                                    type="button"
                                    size="sm"
                                    variant="ghost"
                                    onClick={() => selectTab('organizations')}
                                >
                                    {t('orgAdmin.overview.viewAll')}
                                </Button>
                            </CardHeader>
                            <CardContent className="divide-y divide-[var(--border-subtle)]">
                                {organizations.slice(0, 5).map((org) => (
                                    <div key={org.id} className="flex items-center justify-between gap-3 py-2.5">
                                        <div className="min-w-0">
                                            <p className="truncate text-sm font-medium text-[var(--text-primary)]">
                                                {org.name}
                                            </p>
                                            <p className="truncate font-mono text-xs text-[var(--text-muted)]">
                                                /{org.slug}
                                            </p>
                                        </div>
                                        <div className="flex shrink-0 items-center gap-2 text-xs text-[var(--text-muted)]">
                                            <Badge variant="outline">{org.members_count} members</Badge>
                                            <Badge variant="default">{org.projects_count} projects</Badge>
                                        </div>
                                    </div>
                                ))}
                                {organizations.length === 0 && (
                                    <p className="py-4 text-center text-xs text-[var(--text-muted)]">
                                        {t('orgAdmin.overview.emptyState')}
                                    </p>
                                )}
                            </CardContent>
                        </Card>

                        <Card>
                            <CardHeader className="flex flex-row items-center justify-between">
                                <CardTitle className="flex items-center gap-2 text-sm">
                                    <Users className="size-4 text-[var(--accent-fg)]" />
                                    <span>{t('orgAdmin.overview.recentUsers')}</span>
                                </CardTitle>
                                <Button type="button" size="sm" variant="ghost" onClick={() => selectTab('users')}>
                                    {t('orgAdmin.overview.viewAll')}
                                </Button>
                            </CardHeader>
                            <CardContent className="divide-y divide-[var(--border-subtle)]">
                                {users.slice(0, 5).map((u) => (
                                    <div key={u.id} className="flex items-center justify-between gap-3 py-2.5">
                                        <div className="min-w-0">
                                            <p className="truncate text-sm font-medium text-[var(--text-primary)]">
                                                {u.name}
                                            </p>
                                            <p className="truncate text-xs text-[var(--text-muted)]">{u.email}</p>
                                        </div>
                                        <div className="flex shrink-0 items-center gap-1.5">
                                            {u.is_super_admin && (
                                                <Badge variant="primary">{t('orgAdmin.overview.superAdmin')}</Badge>
                                            )}
                                            {u.suspended_at && (
                                                <Badge variant="danger">{t('orgAdmin.overview.suspended')}</Badge>
                                            )}
                                        </div>
                                    </div>
                                ))}
                                {users.length === 0 && (
                                    <p className="py-4 text-center text-xs text-[var(--text-muted)]">
                                        {t('orgAdmin.overview.emptyState')}
                                    </p>
                                )}
                            </CardContent>
                        </Card>
                    </div>
                </div>
            )}

            {activeTab !== 'dashboard' && (
                <div className="space-y-4">
                    <div className="relative max-w-sm">
                        <Search className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-[var(--text-muted)]" />
                        <Input
                            value={search}
                            onChange={(e) => setSearch(e.target.value)}
                            placeholder={t('orgAdmin.overview.searchPlaceholder')}
                            className="pl-9 text-sm"
                        />
                    </div>

                    {activeTab === 'organizations' && (
                        <Card>
                            <div className="overflow-x-auto">
                                <table className="w-full text-left text-sm">
                                    <thead className="border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] text-xs text-[var(--text-muted)]">
                                        <tr>
                                            <th className="px-4 py-3 font-medium">Organization</th>
                                            <th className="px-4 py-3 font-medium">Slug</th>
                                            <th className="px-4 py-3 font-medium">Members</th>
                                            <th className="px-4 py-3 font-medium">Projects</th>
                                            <th className="px-4 py-3 font-medium">Security</th>
                                            <th className="px-4 py-3 font-medium">Created</th>
                                        </tr>
                                    </thead>
                                    <tbody className="divide-y divide-[var(--border-subtle)]">
                                        {filteredOrgs.map((org) => (
                                            <tr key={org.id} className="hover:bg-[var(--bg-surface)]/50">
                                                <td className="px-4 py-3 font-medium text-[var(--text-primary)]">
                                                    {org.name}
                                                </td>
                                                <td className="px-4 py-3 font-mono text-xs text-[var(--text-muted)]">
                                                    /{org.slug}
                                                </td>
                                                <td className="px-4 py-3">{org.members_count}</td>
                                                <td className="px-4 py-3">{org.projects_count}</td>
                                                <td className="px-4 py-3">
                                                    {org.require_two_factor ? (
                                                        <Badge variant="success">
                                                            {t('orgAdmin.overview.twoFactorRequired')}
                                                        </Badge>
                                                    ) : (
                                                        <span className="text-xs text-[var(--text-muted)]">—</span>
                                                    )}
                                                </td>
                                                <td className="px-4 py-3 text-xs text-[var(--text-muted)]">
                                                    {formatDate(org.created_at)}
                                                </td>
                                            </tr>
                                        ))}
                                        {filteredOrgs.length === 0 && (
                                            <tr>
                                                <td
                                                    colSpan={6}
                                                    className="px-4 py-8 text-center text-sm text-[var(--text-muted)]"
                                                >
                                                    {t('orgAdmin.overview.emptyState')}
                                                </td>
                                            </tr>
                                        )}
                                    </tbody>
                                </table>
                            </div>
                        </Card>
                    )}

                    {activeTab === 'projects' && (
                        <Card>
                            <div className="overflow-x-auto">
                                <table className="w-full text-left text-sm">
                                    <thead className="border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] text-xs text-[var(--text-muted)]">
                                        <tr>
                                            <th className="px-4 py-3 font-medium">Key</th>
                                            <th className="px-4 py-3 font-medium">Project</th>
                                            <th className="px-4 py-3 font-medium">Organization</th>
                                            <th className="px-4 py-3 font-medium">Template</th>
                                            <th className="px-4 py-3 font-medium">Issues</th>
                                            <th className="px-4 py-3 font-medium">Status</th>
                                            <th className="px-4 py-3 font-medium text-right">Actions</th>
                                        </tr>
                                    </thead>
                                    <tbody className="divide-y divide-[var(--border-subtle)]">
                                        {filteredProjects.map((p) => (
                                            <tr key={p.id} className="hover:bg-[var(--bg-surface)]/50">
                                                <td className="px-4 py-3 font-mono text-xs font-semibold text-[var(--accent-fg)]">
                                                    {p.key}
                                                </td>
                                                <td className="px-4 py-3 font-medium text-[var(--text-primary)]">
                                                    {p.name}
                                                </td>
                                                <td className="px-4 py-3 text-xs text-[var(--text-secondary)]">
                                                    {p.organization_name}
                                                </td>
                                                <td className="px-4 py-3">
                                                    <Badge variant="outline" className="capitalize">
                                                        {p.template}
                                                    </Badge>
                                                </td>
                                                <td className="px-4 py-3">{p.issue_counter}</td>
                                                <td className="px-4 py-3">
                                                    {p.archived_at ? (
                                                        <Badge variant="warning">
                                                            {t('orgAdmin.overview.archived')}
                                                        </Badge>
                                                    ) : (
                                                        <Badge variant="success">{t('orgAdmin.overview.active')}</Badge>
                                                    )}
                                                </td>
                                                <td className="px-4 py-3 text-right">
                                                    <Link
                                                        href={`/projects/${p.id}/issues`}
                                                        className="inline-flex items-center gap-1 text-xs font-medium text-[var(--accent-fg)] hover:underline"
                                                    >
                                                        <span>{t('orgAdmin.overview.openProject')}</span>
                                                        <ExternalLink className="size-3" />
                                                    </Link>
                                                </td>
                                            </tr>
                                        ))}
                                        {filteredProjects.length === 0 && (
                                            <tr>
                                                <td
                                                    colSpan={7}
                                                    className="px-4 py-8 text-center text-sm text-[var(--text-muted)]"
                                                >
                                                    {t('orgAdmin.overview.emptyState')}
                                                </td>
                                            </tr>
                                        )}
                                    </tbody>
                                </table>
                            </div>
                        </Card>
                    )}

                    {activeTab === 'users' && (
                        <Card>
                            <div className="overflow-x-auto">
                                <table className="w-full text-left text-sm">
                                    <thead className="border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] text-xs text-[var(--text-muted)]">
                                        <tr>
                                            <th className="px-4 py-3 font-medium">User</th>
                                            <th className="px-4 py-3 font-medium">Role & Status</th>
                                            <th className="px-4 py-3 font-medium">Auth</th>
                                            <th className="px-4 py-3 font-medium">Orgs</th>
                                            <th className="px-4 py-3 font-medium">Created</th>
                                        </tr>
                                    </thead>
                                    <tbody className="divide-y divide-[var(--border-subtle)]">
                                        {filteredUsers.map((u) => (
                                            <tr key={u.id} className="hover:bg-[var(--bg-surface)]/50">
                                                <td className="px-4 py-3">
                                                    <p className="font-medium text-[var(--text-primary)]">{u.name}</p>
                                                    <p className="text-xs text-[var(--text-muted)]">{u.email}</p>
                                                </td>
                                                <td className="px-4 py-3">
                                                    <div className="flex flex-wrap items-center gap-1.5">
                                                        {u.is_super_admin && (
                                                            <Badge variant="primary">
                                                                <ShieldCheck className="size-3" />
                                                                {t('orgAdmin.overview.superAdmin')}
                                                            </Badge>
                                                        )}
                                                        {u.suspended_at ? (
                                                            <Badge variant="danger">
                                                                {t('orgAdmin.overview.suspended')}
                                                            </Badge>
                                                        ) : (
                                                            <Badge variant="success">
                                                                <CheckCircle2 className="size-3" />
                                                                {t('orgAdmin.overview.active')}
                                                            </Badge>
                                                        )}
                                                        {u.two_factor_enabled && (
                                                            <Badge variant="outline">
                                                                {t('orgAdmin.overview.twoFactorEnabled')}
                                                            </Badge>
                                                        )}
                                                    </div>
                                                </td>
                                                <td className="px-4 py-3 font-mono text-xs text-[var(--text-muted)]">
                                                    {u.auth_source}
                                                </td>
                                                <td className="px-4 py-3">{u.organizations_count}</td>
                                                <td className="px-4 py-3 text-xs text-[var(--text-muted)]">
                                                    {formatDate(u.created_at)}
                                                </td>
                                            </tr>
                                        ))}
                                        {filteredUsers.length === 0 && (
                                            <tr>
                                                <td
                                                    colSpan={5}
                                                    className="px-4 py-8 text-center text-sm text-[var(--text-muted)]"
                                                >
                                                    {t('orgAdmin.overview.emptyState')}
                                                </td>
                                            </tr>
                                        )}
                                    </tbody>
                                </table>
                            </div>
                        </Card>
                    )}

                    {activeTab === 'groups' && (
                        <Card>
                            <div className="overflow-x-auto">
                                <table className="w-full text-left text-sm">
                                    <thead className="border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] text-xs text-[var(--text-muted)]">
                                        <tr>
                                            <th className="px-4 py-3 font-medium">Group</th>
                                            <th className="px-4 py-3 font-medium">Organization</th>
                                            <th className="px-4 py-3 font-medium">Members</th>
                                            <th className="px-4 py-3 font-medium">Type</th>
                                            <th className="px-4 py-3 font-medium">Created</th>
                                        </tr>
                                    </thead>
                                    <tbody className="divide-y divide-[var(--border-subtle)]">
                                        {filteredGroups.map((g) => (
                                            <tr key={g.id} className="hover:bg-[var(--bg-surface)]/50">
                                                <td className="px-4 py-3">
                                                    <div className="flex items-center gap-2">
                                                        <UsersRound className="size-3.5 text-[var(--text-muted)]" />
                                                        <span className="font-medium text-[var(--text-primary)]">
                                                            {g.name}
                                                        </span>
                                                    </div>
                                                    <p className="font-mono text-xs text-[var(--text-muted)]">
                                                        {g.slug}
                                                    </p>
                                                </td>
                                                <td className="px-4 py-3 text-xs text-[var(--text-secondary)]">
                                                    {g.organization_name}
                                                </td>
                                                <td className="px-4 py-3">{g.members_count}</td>
                                                <td className="px-4 py-3">
                                                    {g.is_system ? (
                                                        <Badge variant="default">
                                                            {t('orgAdmin.overview.systemGroup')}
                                                        </Badge>
                                                    ) : (
                                                        <Badge variant="outline">Custom</Badge>
                                                    )}
                                                </td>
                                                <td className="px-4 py-3 text-xs text-[var(--text-muted)]">
                                                    {formatDate(g.created_at)}
                                                </td>
                                            </tr>
                                        ))}
                                        {filteredGroups.length === 0 && (
                                            <tr>
                                                <td
                                                    colSpan={5}
                                                    className="px-4 py-8 text-center text-sm text-[var(--text-muted)]"
                                                >
                                                    {t('orgAdmin.overview.emptyState')}
                                                </td>
                                            </tr>
                                        )}
                                    </tbody>
                                </table>
                            </div>
                        </Card>
                    )}
                </div>
            )}
        </SystemSettingsLayout>
    );
}
