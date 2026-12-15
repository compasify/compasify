import { Head, Link } from '@inertiajs/react';
import { ExternalLink, FolderKanban, Layers, Mail, Search, Settings, Users, UsersRound } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { useTranslation } from '@/i18n';
import { OrgAdminLayout, type OrgOverviewTab } from '@/layouts/OrgAdminLayout';

interface OrgOverviewSummary {
    projects_count: number;
    archived_projects_count: number;
    members_count: number;
    groups_count: number;
    pending_invitations_count: number;
    issues_count: number;
}

interface OrgProjectRow {
    id: number;
    key: string;
    name: string;
    template: string;
    access_level: string;
    lead_name: string | null;
    issue_counter: number;
    archived_at: string | null;
    created_at: string;
}

interface OrgMemberRow {
    user_id: number;
    name: string;
    email: string;
    role: string;
    two_factor_enabled: boolean;
    suspended_at: string | null;
    joined_at: string;
}

interface OrgGroupRow {
    id: number;
    name: string;
    slug: string;
    is_system: boolean;
    members_count: number;
}

function getInitialTab(): OrgOverviewTab {
    if (typeof window === 'undefined') return 'dashboard';
    const param = new URLSearchParams(window.location.search).get('tab');
    return param === 'projects' ? 'projects' : 'dashboard';
}

export default function OrgOverview({
    organization,
    summary,
    projects,
    members,
    groups,
}: {
    organization: { id: number; name: string; slug: string; require_two_factor: boolean };
    summary: OrgOverviewSummary;
    projects: OrgProjectRow[];
    members: OrgMemberRow[];
    groups: OrgGroupRow[];
}) {
    const { t } = useTranslation();
    const [activeTab, setActiveTab] = useState<OrgOverviewTab>(getInitialTab);
    const [search, setSearch] = useState('');

    useEffect(() => {
        function handlePopState() {
            setActiveTab(getInitialTab());
        }
        window.addEventListener('popstate', handlePopState);
        return () => window.removeEventListener('popstate', handlePopState);
    }, []);

    function selectTab(tab: OrgOverviewTab) {
        setActiveTab(tab);
        setSearch('');
        if (typeof window !== 'undefined') {
            const url = new URL(window.location.href);
            url.searchParams.set('tab', tab);
            window.history.replaceState(window.history.state, '', url.toString());
        }
    }

    const q = search.trim().toLowerCase();
    const filteredProjects = useMemo(
        () =>
            q
                ? projects.filter(
                      (p) =>
                          p.name.toLowerCase().includes(q) ||
                          p.key.toLowerCase().includes(q) ||
                          (p.lead_name?.toLowerCase().includes(q) ?? false),
                  )
                : projects,
        [projects, q],
    );

    const title = activeTab === 'projects' ? t('orgAdmin.overview.projects') : t('orgAdmin.overview.orgTitle');
    const subtitle =
        activeTab === 'projects'
            ? `${organization.name} · ${summary.projects_count} ${t('orgAdmin.overview.totalProjects').toLowerCase()}`
            : t('orgAdmin.overview.orgSubtitle');

    return (
        <OrgAdminLayout activeOverviewTab={activeTab} onSelectOverviewTab={selectTab}>
            <Head title={`${title} — ${organization.name}`} />

            <div className="space-y-6">
                <header className="border-b border-[var(--border-subtle)] pb-5">
                    <h1 className="text-xl font-semibold tracking-tight text-[var(--text-primary)]">{title}</h1>
                    <p className="mt-1 text-sm text-[var(--text-muted)]">{subtitle}</p>
                </header>

                {activeTab === 'dashboard' && (
                    <div className="space-y-6" data-testid="org-overview-dashboard">
                        <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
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

                            <Link
                                href="/organizations/members"
                                className="rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-4 text-left transition-colors hover:border-[var(--accent-primary)]/50"
                            >
                                <div className="flex items-center justify-between text-xs font-medium text-[var(--text-muted)]">
                                    <span>{t('orgAdmin.overview.totalMembers')}</span>
                                    <Users className="size-4 text-[var(--accent-fg)]" />
                                </div>
                                <p className="mt-2 text-2xl font-bold text-[var(--text-primary)]">
                                    {summary.members_count}
                                </p>
                                <p className="mt-1 flex items-center gap-1 text-[11px] text-[var(--text-muted)]">
                                    <Mail className="size-3" />
                                    <span>
                                        {summary.pending_invitations_count}{' '}
                                        {t('orgAdmin.overview.pendingInvites').toLowerCase()}
                                    </span>
                                </p>
                            </Link>

                            <Link
                                href="/organizations/groups"
                                className="rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-4 text-left transition-colors hover:border-[var(--accent-primary)]/50"
                            >
                                <div className="flex items-center justify-between text-xs font-medium text-[var(--text-muted)]">
                                    <span>{t('orgAdmin.overview.totalGroups')}</span>
                                    <UsersRound className="size-4 text-[var(--accent-fg)]" />
                                </div>
                                <p className="mt-2 text-2xl font-bold text-[var(--text-primary)]">
                                    {summary.groups_count}
                                </p>
                                <p className="mt-1 text-[11px] text-[var(--text-muted)]">
                                    {groups.filter((g) => g.is_system).length}{' '}
                                    {t('orgAdmin.overview.systemGroup').toLowerCase()}
                                </p>
                            </Link>

                            <div className="rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-4">
                                <div className="flex items-center justify-between text-xs font-medium text-[var(--text-muted)]">
                                    <span>{t('orgAdmin.overview.totalIssues')}</span>
                                    <Layers className="size-4 text-[var(--accent-fg)]" />
                                </div>
                                <p className="mt-2 text-2xl font-bold text-[var(--text-primary)]">
                                    {summary.issues_count}
                                </p>
                                <p className="mt-1 text-[11px] text-[var(--text-muted)]">/{organization.slug}</p>
                            </div>
                        </div>

                        <div className="grid gap-6 lg:grid-cols-2">
                            <Card>
                                <CardHeader className="flex flex-row items-center justify-between">
                                    <CardTitle className="flex items-center gap-2 text-sm">
                                        <FolderKanban className="size-4 text-[var(--accent-fg)]" />
                                        <span>{t('orgAdmin.overview.recentProjects')}</span>
                                    </CardTitle>
                                    <Button
                                        type="button"
                                        size="sm"
                                        variant="ghost"
                                        onClick={() => selectTab('projects')}
                                    >
                                        {t('orgAdmin.overview.viewAll')}
                                    </Button>
                                </CardHeader>
                                <CardContent className="divide-y divide-[var(--border-subtle)]">
                                    {projects.slice(0, 5).map((p) => (
                                        <div key={p.id} className="flex items-center justify-between gap-3 py-2.5">
                                            <div className="min-w-0">
                                                <div className="flex items-center gap-2">
                                                    <span className="font-mono text-xs font-semibold text-[var(--accent-fg)]">
                                                        {p.key}
                                                    </span>
                                                    <Link
                                                        href={`/projects/${p.id}/issues`}
                                                        className="truncate text-sm font-medium text-[var(--text-primary)] hover:underline"
                                                    >
                                                        {p.name}
                                                    </Link>
                                                </div>
                                                <p className="text-xs text-[var(--text-muted)]">
                                                    {p.issue_counter} issues · {p.template}
                                                </p>
                                            </div>
                                            {p.archived_at ? (
                                                <Badge variant="warning">{t('orgAdmin.overview.archived')}</Badge>
                                            ) : (
                                                <Badge variant="success">{t('orgAdmin.overview.active')}</Badge>
                                            )}
                                        </div>
                                    ))}
                                    {projects.length === 0 && (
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
                                        <span>{t('orgAdmin.overview.members')}</span>
                                    </CardTitle>
                                    <Button type="button" size="sm" variant="ghost" asChild>
                                        <Link href="/organizations/members">{t('orgAdmin.overview.viewAll')}</Link>
                                    </Button>
                                </CardHeader>
                                <CardContent className="divide-y divide-[var(--border-subtle)]">
                                    {members.slice(0, 5).map((m) => (
                                        <div key={m.user_id} className="flex items-center justify-between gap-3 py-2.5">
                                            <div className="min-w-0">
                                                <p className="truncate text-sm font-medium text-[var(--text-primary)]">
                                                    {m.name}
                                                </p>
                                                <p className="truncate text-xs text-[var(--text-muted)]">{m.email}</p>
                                            </div>
                                            <div className="flex shrink-0 items-center gap-1.5">
                                                <Badge variant="outline" className="capitalize">
                                                    {m.role}
                                                </Badge>
                                                {m.suspended_at && (
                                                    <Badge variant="danger">{t('orgAdmin.overview.suspended')}</Badge>
                                                )}
                                            </div>
                                        </div>
                                    ))}
                                    {members.length === 0 && (
                                        <p className="py-4 text-center text-xs text-[var(--text-muted)]">
                                            {t('orgAdmin.overview.emptyState')}
                                        </p>
                                    )}
                                </CardContent>
                            </Card>
                        </div>
                    </div>
                )}

                {activeTab === 'projects' && (
                    <div className="space-y-4" data-testid="org-overview-projects">
                        <div className="relative max-w-sm">
                            <Search className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-[var(--text-muted)]" />
                            <Input
                                value={search}
                                onChange={(e) => setSearch(e.target.value)}
                                placeholder={t('orgAdmin.overview.searchPlaceholder')}
                                className="pl-9 text-sm"
                            />
                        </div>

                        <Card>
                            <div className="overflow-x-auto">
                                <table className="w-full text-left text-sm">
                                    <thead className="border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] text-xs text-[var(--text-muted)]">
                                        <tr>
                                            <th className="px-4 py-3 font-medium">Key</th>
                                            <th className="px-4 py-3 font-medium">Project</th>
                                            <th className="px-4 py-3 font-medium">Lead</th>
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
                                                    {p.lead_name ?? '—'}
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
                                                <td className="px-4 py-3">
                                                    <div className="flex items-center justify-end gap-3">
                                                        <Link
                                                            href={`/projects/${p.id}/settings`}
                                                            className="inline-flex items-center gap-1 text-xs text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                                                        >
                                                            <Settings className="size-3" />
                                                            <span>{t('orgAdmin.overview.projectSettings')}</span>
                                                        </Link>
                                                        <Link
                                                            href={`/projects/${p.id}/issues`}
                                                            className="inline-flex items-center gap-1 text-xs font-medium text-[var(--accent-fg)] hover:underline"
                                                        >
                                                            <span>{t('orgAdmin.overview.openProject')}</span>
                                                            <ExternalLink className="size-3" />
                                                        </Link>
                                                    </div>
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
                    </div>
                )}
            </div>
        </OrgAdminLayout>
    );
}
