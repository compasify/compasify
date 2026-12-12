import { Head, Link, usePage } from '@inertiajs/react';
import type { EChartsOption } from 'echarts';
import { Activity, AlertTriangle, CheckCircle2, Clock, Layers, Users } from 'lucide-react';
import { useMemo } from 'react';
import { EChart } from '@/components/charts/EChart';
import { EmptyState } from '@/components/empty/EmptyState';
import { IssueTypeIcon, PriorityIcon, StatusBadge } from '@/components/icons/JiraIcons';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Badge } from '@/components/ui/badge';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { SharedPageProps, UserSummary } from '@/types/auth';
import type { StatusCategory } from '@/types/issue';
import type { Project, ProjectTeamMiniDto } from '@/types/org';

interface SummaryStats {
    total: number;
    completed: number;
    open: number;
    overdue: number;
    created_last_7_days: number;
}

interface StatusBreakdownItem {
    id: number;
    name: string;
    slug: string;
    category: StatusCategory;
    count: number;
}

interface PriorityBreakdownItem {
    id: number;
    name: string;
    slug: string;
    rank: number;
    color: string;
    count: number;
}

interface TypeBreakdownItem {
    id: number;
    name: string;
    slug: string;
    icon: string;
    color: string;
    count: number;
}

interface WorkloadItem {
    assignee: UserSummary | null;
    count: number;
    done_count: number;
}

interface SummaryActivityItem {
    id: number;
    issue_id: number;
    issue_key: string;
    issue_summary: string;
    actor: UserSummary | null;
    action: string;
    field_name: string | null;
    old_display: string | null;
    new_display: string | null;
    created_at: string;
}

function categoryColor(cat: StatusCategory): string {
    if (cat === 'done') return '#1F845A';
    if (cat === 'in_progress') return '#0C66E4';
    return '#8C9BAB';
}

export default function ProjectSummary({
    project,
    stats,
    statusBreakdown = [],
    priorityBreakdown = [],
    typeBreakdown = [],
    workload = [],
    recentActivities = [],
    contributingTeams = [],
}: {
    project: Project;
    stats: SummaryStats;
    statusBreakdown?: StatusBreakdownItem[];
    priorityBreakdown?: PriorityBreakdownItem[];
    typeBreakdown?: TypeBreakdownItem[];
    workload?: WorkloadItem[];
    recentActivities?: SummaryActivityItem[];
    contributingTeams?: ProjectTeamMiniDto[];
}) {
    const { t } = useTranslation();
    const { projectContext } = usePage<SharedPageProps>().props;
    const teams = projectContext?.contributingTeams ?? contributingTeams;

    const statusChartOption = useMemo<EChartsOption>(
        () => ({
            tooltip: {
                trigger: 'item',
                formatter: '{b}: {c} ({d}%)',
            },
            legend: {
                bottom: 0,
                type: 'scroll',
            },
            series: [
                {
                    name: t('projects.summaryPage.statusBreakdown'),
                    type: 'pie',
                    radius: ['50%', '74%'],
                    center: ['50%', '44%'],
                    avoidLabelOverlap: true,
                    label: { show: false },
                    data: statusBreakdown.map((st) => ({
                        name: st.name,
                        value: st.count,
                        itemStyle: { color: categoryColor(st.category) },
                    })),
                },
            ],
        }),
        [statusBreakdown, t],
    );

    const maxPriorityCount = Math.max(1, ...priorityBreakdown.map((p) => p.count));
    const maxTypeCount = Math.max(1, ...typeBreakdown.map((tp) => tp.count));

    return (
        <ProjectLayout project={project} activeTab="summary" tabs>
            <Head title={`${project.key} · ${t('projects.summaryPage.title')}`} />
            <div className="space-y-6" data-testid="project-summary-page">
                <div>
                    <h1 className="text-2xl font-bold tracking-tight" data-testid="summary-title">
                        {t('projects.summaryPage.title')}
                    </h1>
                    <p className="text-sm text-[var(--text-muted)]">
                        {t('projects.summaryPage.subtitle', { name: project.name })}
                    </p>
                </div>

                {/* KPI Cards */}
                <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
                    <Card>
                        <CardContent className="flex items-center justify-between p-4">
                            <div>
                                <p className="text-xs text-[var(--text-muted)]">
                                    {t('projects.summaryPage.totalIssues')}
                                </p>
                                <p className="text-2xl font-bold" data-testid="summary-stat-total">
                                    {stats.total}
                                </p>
                                <p className="mt-0.5 text-[11px] text-[var(--text-muted)]">
                                    {t('projects.summaryPage.createdLast7Days', {
                                        count: stats.created_last_7_days,
                                    })}
                                </p>
                            </div>
                            <Layers className="h-5 w-5 text-[var(--accent-primary)]" />
                        </CardContent>
                    </Card>

                    <Card>
                        <CardContent className="flex items-center justify-between p-4">
                            <div>
                                <p className="text-xs text-[var(--text-muted)]">
                                    {t('projects.summaryPage.completedIssues')}
                                </p>
                                <p className="text-2xl font-bold" data-testid="summary-stat-completed">
                                    {stats.completed}
                                </p>
                                <p className="mt-0.5 text-[11px] text-[var(--text-muted)]">
                                    {stats.total > 0 ? `${Math.round((stats.completed / stats.total) * 100)}%` : '0%'}
                                </p>
                            </div>
                            <CheckCircle2 className="h-5 w-5 text-[#1F845A]" />
                        </CardContent>
                    </Card>

                    <Card>
                        <CardContent className="flex items-center justify-between p-4">
                            <div>
                                <p className="text-xs text-[var(--text-muted)]">
                                    {t('projects.summaryPage.openIssues')}
                                </p>
                                <p className="text-2xl font-bold" data-testid="summary-stat-open">
                                    {stats.open}
                                </p>
                            </div>
                            <Clock className="h-5 w-5 text-[#0C66E4]" />
                        </CardContent>
                    </Card>

                    <Card>
                        <CardContent className="flex items-center justify-between p-4">
                            <div>
                                <p className="text-xs text-[var(--text-muted)]">
                                    {t('projects.summaryPage.overdueIssues')}
                                </p>
                                <p
                                    className={`text-2xl font-bold ${stats.overdue > 0 ? 'text-[var(--danger-fg)]' : ''}`}
                                    data-testid="summary-stat-overdue"
                                >
                                    {stats.overdue}
                                </p>
                            </div>
                            <AlertTriangle
                                className={`h-5 w-5 ${stats.overdue > 0 ? 'text-[var(--danger-fg)]' : 'text-[var(--text-muted)]'}`}
                            />
                        </CardContent>
                    </Card>
                </div>

                {/* Charts & Breakdowns */}
                <div className="grid gap-5 lg:grid-cols-2">
                    <Card>
                        <CardHeader className="pb-2">
                            <CardTitle className="text-sm font-semibold">
                                {t('projects.summaryPage.statusBreakdown')}
                            </CardTitle>
                        </CardHeader>
                        <CardContent>
                            {statusBreakdown.length === 0 ? (
                                <p className="py-8 text-center text-xs text-[var(--text-muted)]">
                                    {t('projects.summaryPage.noData')}
                                </p>
                            ) : (
                                <div className="space-y-3">
                                    <EChart option={statusChartOption} height={240} testId="summary-status-chart" />
                                    <div className="flex flex-wrap gap-2">
                                        {statusBreakdown.map((st) => (
                                            <div key={st.id} className="flex items-center gap-1.5 text-xs">
                                                <StatusBadge name={st.name} category={st.category} />
                                                <span className="font-mono font-semibold">{st.count}</span>
                                            </div>
                                        ))}
                                    </div>
                                </div>
                            )}
                        </CardContent>
                    </Card>

                    <Card>
                        <CardHeader className="pb-2">
                            <CardTitle className="text-sm font-semibold">
                                {t('projects.summaryPage.priorityBreakdown')}
                            </CardTitle>
                        </CardHeader>
                        <CardContent>
                            {priorityBreakdown.length === 0 ? (
                                <p className="py-8 text-center text-xs text-[var(--text-muted)]">
                                    {t('projects.summaryPage.noData')}
                                </p>
                            ) : (
                                <div className="space-y-3 pt-1">
                                    {priorityBreakdown.map((pr) => {
                                        const pct = Math.round((pr.count / maxPriorityCount) * 100);
                                        return (
                                            <div key={pr.id} className="space-y-1">
                                                <div className="flex items-center justify-between text-xs">
                                                    <span className="inline-flex items-center gap-1.5 font-medium">
                                                        <PriorityIcon slug={pr.slug} color={pr.color} size={13} />
                                                        <span>{pr.name}</span>
                                                    </span>
                                                    <span className="font-mono text-[var(--text-muted)]">
                                                        {pr.count}
                                                    </span>
                                                </div>
                                                <div className="h-2 w-full overflow-hidden rounded-full bg-[var(--bg-subtle)]">
                                                    <div
                                                        className="h-full rounded-full transition-all"
                                                        style={{
                                                            width: `${pct}%`,
                                                            backgroundColor: pr.color || '#0C66E4',
                                                        }}
                                                    />
                                                </div>
                                            </div>
                                        );
                                    })}
                                </div>
                            )}
                        </CardContent>
                    </Card>

                    <Card>
                        <CardHeader className="pb-2">
                            <CardTitle className="text-sm font-semibold">
                                {t('projects.summaryPage.typeBreakdown')}
                            </CardTitle>
                        </CardHeader>
                        <CardContent>
                            {typeBreakdown.length === 0 ? (
                                <p className="py-8 text-center text-xs text-[var(--text-muted)]">
                                    {t('projects.summaryPage.noData')}
                                </p>
                            ) : (
                                <div className="space-y-3 pt-1">
                                    {typeBreakdown.map((tp) => {
                                        const pct = Math.round((tp.count / maxTypeCount) * 100);
                                        return (
                                            <div key={tp.id} className="space-y-1">
                                                <div className="flex items-center justify-between text-xs">
                                                    <span className="inline-flex items-center gap-1.5 font-medium">
                                                        <IssueTypeIcon
                                                            slug={tp.slug}
                                                            icon={tp.icon}
                                                            color={tp.color}
                                                            size={14}
                                                        />
                                                        <span>{tp.name}</span>
                                                    </span>
                                                    <span className="font-mono text-[var(--text-muted)]">
                                                        {tp.count}
                                                    </span>
                                                </div>
                                                <div className="h-2 w-full overflow-hidden rounded-full bg-[var(--bg-subtle)]">
                                                    <div
                                                        className="h-full rounded-full transition-all"
                                                        style={{
                                                            width: `${pct}%`,
                                                            backgroundColor: tp.color || '#0C66E4',
                                                        }}
                                                    />
                                                </div>
                                            </div>
                                        );
                                    })}
                                </div>
                            )}
                        </CardContent>
                    </Card>

                    <Card>
                        <CardHeader className="pb-2">
                            <CardTitle className="text-sm font-semibold">
                                {t('projects.summaryPage.workload')}
                            </CardTitle>
                        </CardHeader>
                        <CardContent>
                            {workload.length === 0 ? (
                                <p className="py-8 text-center text-xs text-[var(--text-muted)]">
                                    {t('projects.summaryPage.noData')}
                                </p>
                            ) : (
                                <div className="space-y-3 pt-1">
                                    {workload.map((row, idx) => {
                                        const pct = stats.total > 0 ? Math.round((row.count / stats.total) * 100) : 0;
                                        const name = row.assignee?.name ?? t('projects.summaryPage.unassigned');
                                        return (
                                            <div
                                                key={row.assignee?.id ?? `unassigned-${idx}`}
                                                className="space-y-1 text-xs"
                                            >
                                                <div className="flex items-center justify-between gap-2">
                                                    <span className="flex items-center gap-2 min-w-0">
                                                        <Avatar className="h-5 w-5 shrink-0">
                                                            {row.assignee?.avatar_url && (
                                                                <AvatarImage src={row.assignee.avatar_url} />
                                                            )}
                                                            <AvatarFallback className="text-[9px]">
                                                                {name.slice(0, 2).toUpperCase()}
                                                            </AvatarFallback>
                                                        </Avatar>
                                                        <span className="truncate font-medium">{name}</span>
                                                    </span>
                                                    <span className="shrink-0 font-mono text-[var(--text-muted)]">
                                                        {row.done_count}/{row.count}
                                                    </span>
                                                </div>
                                                <div className="h-2 w-full overflow-hidden rounded-full bg-[var(--bg-subtle)]">
                                                    <div
                                                        className="h-full rounded-full bg-[var(--accent-primary)] transition-all"
                                                        style={{ width: `${pct}%` }}
                                                    />
                                                </div>
                                            </div>
                                        );
                                    })}
                                </div>
                            )}
                        </CardContent>
                    </Card>
                </div>

                {/* Recent Activity & Contributing Teams */}
                <div className="grid gap-5 lg:grid-cols-3">
                    <Card className="lg:col-span-2">
                        <CardHeader className="pb-2">
                            <CardTitle className="flex items-center gap-2 text-sm font-semibold">
                                <Activity className="h-4 w-4 text-[var(--accent-fg)]" />
                                <span>{t('projects.summaryPage.recentActivity')}</span>
                            </CardTitle>
                        </CardHeader>
                        <CardContent>
                            {recentActivities.length === 0 ? (
                                <EmptyState
                                    variant="generic"
                                    title={t('projects.summaryPage.recentActivity')}
                                    description={t('projects.summaryPage.noActivity')}
                                    className="py-8"
                                />
                            ) : (
                                <div className="divide-y divide-[var(--border-subtle)]">
                                    {recentActivities.map((act) => (
                                        <div key={act.id} className="flex items-start gap-2.5 py-2.5 text-xs">
                                            <Avatar className="h-6 w-6 shrink-0">
                                                {act.actor?.avatar_url && <AvatarImage src={act.actor.avatar_url} />}
                                                <AvatarFallback className="text-[9px]">
                                                    {(act.actor?.name ?? 'SY').slice(0, 2).toUpperCase()}
                                                </AvatarFallback>
                                            </Avatar>
                                            <div className="min-w-0 flex-1 space-y-0.5">
                                                <p className="text-[var(--text-primary)]">
                                                    <span className="font-semibold">{act.actor?.name ?? 'System'}</span>{' '}
                                                    <span className="text-[var(--text-secondary)]">
                                                        {act.action}
                                                        {act.field_name ? ` ${act.field_name}` : ''}
                                                    </span>{' '}
                                                    <Link
                                                        href={`/browse/${act.issue_key}`}
                                                        className="font-mono font-semibold text-[var(--accent-fg)] hover:underline"
                                                    >
                                                        {act.issue_key}
                                                    </Link>
                                                </p>
                                                {(act.old_display || act.new_display) && (
                                                    <p className="text-[11px] text-[var(--text-muted)]">
                                                        {act.old_display && (
                                                            <span className="line-through mr-1.5">
                                                                {act.old_display}
                                                            </span>
                                                        )}
                                                        {act.old_display && act.new_display && (
                                                            <span className="mr-1.5">→</span>
                                                        )}
                                                        {act.new_display && (
                                                            <span className="font-medium text-[var(--text-primary)]">
                                                                {act.new_display}
                                                            </span>
                                                        )}
                                                    </p>
                                                )}
                                                <p className="text-[10px] text-[var(--text-muted)]">
                                                    {new Date(act.created_at).toLocaleString()}
                                                </p>
                                            </div>
                                        </div>
                                    ))}
                                </div>
                            )}
                        </CardContent>
                    </Card>

                    <Card>
                        <CardHeader className="pb-2">
                            <CardTitle className="flex items-center gap-2 text-sm font-semibold">
                                <Users className="h-4 w-4 text-[var(--accent-fg)]" />
                                <span>{t('projects.summaryPage.contributingTeams')}</span>
                            </CardTitle>
                        </CardHeader>
                        <CardContent>
                            {teams.length === 0 ? (
                                <p className="py-6 text-center text-xs text-[var(--text-muted)]">
                                    {t('projects.header.noTeamsLinked')}
                                </p>
                            ) : (
                                <div className="space-y-2">
                                    {teams.map((team) => (
                                        <Link
                                            key={team.id}
                                            href={`/teams/${team.id}`}
                                            className="flex items-center justify-between rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] px-3 py-2 text-xs hover:bg-[var(--bg-hover)]"
                                        >
                                            <span className="flex items-center gap-2 min-w-0">
                                                <span
                                                    className="h-2.5 w-2.5 shrink-0 rounded-full"
                                                    style={{ backgroundColor: team.avatar_color || '#0C66E4' }}
                                                />
                                                <span className="truncate font-medium text-[var(--text-primary)]">
                                                    {team.name}
                                                </span>
                                            </span>
                                            <Badge variant="outline" className="shrink-0 text-[10px]">
                                                {team.member_count}
                                            </Badge>
                                        </Link>
                                    ))}
                                </div>
                            )}
                        </CardContent>
                    </Card>
                </div>
            </div>
        </ProjectLayout>
    );
}
