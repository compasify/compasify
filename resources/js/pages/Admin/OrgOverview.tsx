import { Head, Link } from '@inertiajs/react';
import { ExternalLink, FolderKanban, Layers, LayoutDashboard, Search, Settings, Users, UsersRound } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { StatTile } from '@/components/admin/StatTile';
import {
    SettingsCard,
    SettingsEmpty,
    SettingsPageHeader,
    SettingsRow,
    SettingsRows,
    SettingsTable,
} from '@/components/settings/SettingsPrimitives';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { useTranslation } from '@/i18n';
import { OrgAdminLayout, type OrgOverviewTab } from '@/layouts/OrgAdminLayout';
import type { OrgRole, ProjectTemplate } from '@/types/auth';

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
    template: ProjectTemplate;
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
    role: OrgRole;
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

            <SettingsPageHeader
                icon={activeTab === 'projects' ? FolderKanban : LayoutDashboard}
                title={title}
                subtitle={subtitle}
            />

            {activeTab === 'dashboard' && (
                <div className="space-y-6" data-testid="org-overview-dashboard">
                    <div className="grid grid-cols-2 gap-4 lg:grid-cols-4">
                        <StatTile
                            onClick={() => selectTab('projects')}
                            icon={FolderKanban}
                            label={t('orgAdmin.overview.totalProjects')}
                            value={summary.projects_count}
                            hint={t('orgAdmin.overview.archivedCount', {
                                count: summary.archived_projects_count,
                            })}
                        />
                        <StatTile
                            href="/organizations/members"
                            icon={Users}
                            label={t('orgAdmin.overview.totalMembers')}
                            value={summary.members_count}
                            hint={`${summary.pending_invitations_count} ${t('orgAdmin.overview.pendingInvites').toLowerCase()}`}
                        />
                        <StatTile
                            href="/organizations/groups"
                            icon={UsersRound}
                            label={t('orgAdmin.overview.totalGroups')}
                            value={summary.groups_count}
                            hint={`${groups.filter((g) => g.is_system).length} ${t('orgAdmin.overview.systemGroup').toLowerCase()}`}
                        />
                        <StatTile
                            icon={Layers}
                            label={t('orgAdmin.overview.totalIssues')}
                            value={summary.issues_count}
                            hint={`/${organization.slug}`}
                        />
                    </div>

                    <div className="grid items-start gap-6 lg:grid-cols-2">
                        <SettingsCard
                            title={t('orgAdmin.overview.recentProjects')}
                            action={
                                <Button type="button" size="sm" variant="ghost" onClick={() => selectTab('projects')}>
                                    {t('orgAdmin.overview.viewAll')}
                                </Button>
                            }
                        >
                            {projects.length === 0 ? (
                                <SettingsEmpty>{t('orgAdmin.overview.emptyState')}</SettingsEmpty>
                            ) : (
                                <SettingsRows>
                                    {projects.slice(0, 5).map((p) => (
                                        <SettingsRow
                                            key={p.id}
                                            inactive={p.archived_at !== null}
                                            title={
                                                <Link href={`/projects/${p.id}/issues`} className="hover:underline">
                                                    {p.name}
                                                </Link>
                                            }
                                            meta={
                                                <>
                                                    <span className="font-mono text-xs font-normal text-[var(--text-muted)]">
                                                        {p.key}
                                                    </span>
                                                    {p.archived_at && (
                                                        <Badge variant="warning">
                                                            {t('orgAdmin.overview.archived')}
                                                        </Badge>
                                                    )}
                                                </>
                                            }
                                            description={`${p.issue_counter} ${t('orgAdmin.overview.totalIssues').toLowerCase()} · ${t(`projects.${p.template}`)}`}
                                        />
                                    ))}
                                </SettingsRows>
                            )}
                        </SettingsCard>

                        <SettingsCard
                            title={t('orgAdmin.overview.members')}
                            action={
                                <Button type="button" size="sm" variant="ghost" asChild>
                                    <Link href="/organizations/members">{t('orgAdmin.overview.viewAll')}</Link>
                                </Button>
                            }
                        >
                            {members.length === 0 ? (
                                <SettingsEmpty>{t('orgAdmin.overview.emptyState')}</SettingsEmpty>
                            ) : (
                                <SettingsRows>
                                    {members.slice(0, 5).map((m) => (
                                        <SettingsRow
                                            key={m.user_id}
                                            inactive={m.suspended_at !== null}
                                            title={m.name}
                                            meta={
                                                <>
                                                    <span className="text-xs font-normal text-[var(--text-muted)]">
                                                        {t(`common.${m.role}`)}
                                                    </span>
                                                    {m.suspended_at && (
                                                        <Badge variant="danger">
                                                            {t('orgAdmin.overview.suspended')}
                                                        </Badge>
                                                    )}
                                                </>
                                            }
                                            description={m.email}
                                        />
                                    ))}
                                </SettingsRows>
                            )}
                        </SettingsCard>
                    </div>
                </div>
            )}

            {activeTab === 'projects' && (
                <SettingsCard data-testid="org-overview-projects">
                    <div className="px-5 py-4">
                        <div className="relative max-w-sm">
                            <Search className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-[var(--text-muted)]" />
                            <Input
                                value={search}
                                onChange={(e) => setSearch(e.target.value)}
                                placeholder={t('orgAdmin.overview.searchPlaceholder')}
                                aria-label={t('orgAdmin.overview.searchPlaceholder')}
                                className="pl-9 text-sm"
                            />
                        </div>
                    </div>
                    {filteredProjects.length === 0 ? (
                        <SettingsEmpty>{t('orgAdmin.overview.emptyState')}</SettingsEmpty>
                    ) : (
                        <SettingsTable>
                            <table>
                                <thead>
                                    <tr>
                                        <th>{t('ui.colKey')}</th>
                                        <th>{t('projects.nameLabel')}</th>
                                        <th>{t('projects.leadLabel')}</th>
                                        <th>{t('projects.templateLabel')}</th>
                                        <th className="text-right">{t('orgAdmin.overview.totalIssues')}</th>
                                        <th>{t('issues.status')}</th>
                                        <th className="text-right">{t('common.actions')}</th>
                                    </tr>
                                </thead>
                                <tbody>
                                    {filteredProjects.map((p) => (
                                        <tr key={p.id}>
                                            <td className="font-mono text-xs whitespace-nowrap text-[var(--text-secondary)]">
                                                {p.key}
                                            </td>
                                            <td className="min-w-40 font-medium text-[var(--text-primary)]">
                                                {p.name}
                                            </td>
                                            <td className="whitespace-nowrap text-[var(--text-secondary)]">
                                                {p.lead_name ?? '—'}
                                            </td>
                                            <td className="text-[var(--text-secondary)]">
                                                {t(`projects.${p.template}`)}
                                            </td>
                                            <td className="text-right tabular-nums">{p.issue_counter}</td>
                                            <td className="whitespace-nowrap">
                                                {p.archived_at ? (
                                                    <Badge variant="warning">{t('orgAdmin.overview.archived')}</Badge>
                                                ) : (
                                                    <span className="text-[var(--text-secondary)]">
                                                        {t('orgAdmin.overview.active')}
                                                    </span>
                                                )}
                                            </td>
                                            <td>
                                                <div className="flex items-center justify-end gap-1">
                                                    <Button size="sm" variant="ghost" asChild>
                                                        <Link href={`/projects/${p.id}/settings`}>
                                                            <Settings className="size-3.5" />
                                                            {t('orgAdmin.overview.projectSettings')}
                                                        </Link>
                                                    </Button>
                                                    <Button size="sm" variant="ghost" asChild>
                                                        <Link href={`/projects/${p.id}/issues`}>
                                                            {t('orgAdmin.overview.openProject')}
                                                            <ExternalLink className="size-3.5" />
                                                        </Link>
                                                    </Button>
                                                </div>
                                            </td>
                                        </tr>
                                    ))}
                                </tbody>
                            </table>
                        </SettingsTable>
                    )}
                </SettingsCard>
            )}
        </OrgAdminLayout>
    );
}
