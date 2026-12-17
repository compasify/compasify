import { Head, Link } from '@inertiajs/react';
import { Activity, BarChart3, Clock, Flame, Layers, TrendingUp } from 'lucide-react';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { useTranslation } from '@/i18n';
import { ProjectSearch, useProjectSearch } from '@/components/shell/ProjectSearch';
import { ProjectWidgets } from '@/components/projects/ProjectWidgets';
import { WeeklyActivity, type WeeklyActivityPoint } from '@/components/projects/WeeklyActivity';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { SprintDto } from '@/types/board';
import type { Project } from '@/types/org';

export default function ReportsIndex({
    project,
    summary,
    weekly = [],
}: {
    project: Project;
    weekly?: WeeklyActivityPoint[];
    summary: {
        totalIssues: number;
        resolvedIssues: number;
        activeSprint: SprintDto | null;
        closedSprintsCount: number;
    };
}) {
    const { t } = useTranslation();
    const search = useProjectSearch();

    const cards = [
        {
            href: `/projects/${project.id}/reports/burndown`,
            title: t('agile.reports.burndownTitle'),
            desc: t('agile.reports.burndownDesc'),
            icon: Flame,
            testId: 'report-card-burndown',
        },
        {
            href: `/projects/${project.id}/reports/burnup`,
            title: t('agile.reports.burnupTitle'),
            desc: t('agile.reports.burnupDesc'),
            icon: TrendingUp,
            testId: 'report-card-burnup',
        },
        {
            href: `/projects/${project.id}/reports/release-burndown`,
            title: t('agile.reports.releaseBurndownTitle'),
            desc: t('agile.reports.releaseBurndownDesc'),
            icon: Layers,
            testId: 'report-card-release-burndown',
        },
        {
            href: `/projects/${project.id}/reports/epic-burndown`,
            title: t('agile.reports.epicBurndownTitle'),
            desc: t('agile.reports.epicBurndownDesc'),
            icon: Activity,
            testId: 'report-card-epic-burndown',
        },
        {
            href: `/projects/${project.id}/reports/velocity`,
            title: t('agile.reports.velocityTitle'),
            desc: t('agile.reports.velocityDesc'),
            icon: BarChart3,
            testId: 'report-card-velocity',
        },
        {
            href: `/projects/${project.id}/reports/cfd`,
            title: t('agile.reports.cfdTitle'),
            desc: t('agile.reports.cfdDesc'),
            icon: Layers,
            testId: 'report-card-cfd',
        },
        {
            href: `/projects/${project.id}/reports/control`,
            title: t('agile.reports.controlTitle'),
            desc: t('agile.reports.controlDesc'),
            icon: Clock,
            testId: 'report-card-control',
        },
        {
            href: `/projects/${project.id}/reports/created-vs-resolved`,
            title: t('agile.reports.createdResolvedTitle'),
            desc: t('agile.reports.createdResolvedDesc'),
            icon: TrendingUp,
            testId: 'report-card-created-resolved',
        },
    ];

    return (
        <ProjectLayout project={project} tabs>
            <Head title={`${project.key} · ${t('agile.reports.title')}`} />
            <div className="space-y-6">
                <ProjectWidgets
                    projectId={project.id}
                    preference="reportWidgets"
                    widgets={[
                        {
                            id: 'overview',
                            title: t('projectWidgets.overview'),
                            wide: true,
                            content: (
                                <div className="grid gap-4 sm:grid-cols-3">
                                    <Card>
                                        <CardContent className="p-4 flex items-center justify-between">
                                            <div>
                                                <p className="text-xs text-[var(--text-muted)]">
                                                    {t('projects.issuesListTitle')}
                                                </p>
                                                <p className="text-2xl font-bold">{summary.totalIssues}</p>
                                            </div>
                                            <Activity className="h-5 w-5 text-[var(--accent-primary)]" />
                                        </CardContent>
                                    </Card>
                                    <Card>
                                        <CardContent className="p-4 flex items-center justify-between">
                                            <div>
                                                <p className="text-xs text-[var(--text-muted)]">
                                                    {t('issues.resolved')}
                                                </p>
                                                <p className="text-2xl font-bold">{summary.resolvedIssues}</p>
                                            </div>
                                            <TrendingUp className="h-5 w-5 text-[#1F845A]" />
                                        </CardContent>
                                    </Card>
                                    <Card>
                                        <CardContent className="p-4 flex items-center justify-between">
                                            <div>
                                                <p className="text-xs text-[var(--text-muted)]">
                                                    {t('ui.activeSprintTitle')}
                                                </p>
                                                <p className="text-sm font-semibold truncate">
                                                    {summary.activeSprint?.name ??
                                                        t('ui.closedCount', { count: summary.closedSprintsCount })}
                                                </p>
                                            </div>
                                            <BarChart3 className="h-5 w-5 text-[#904EE2]" />
                                        </CardContent>
                                    </Card>
                                </div>
                            ),
                        },
                        {
                            id: 'weekly',
                            title: t('projectWidgets.weekly'),
                            wide: true,
                            content: (
                                <WeeklyActivity
                                    points={weekly}
                                    reportUrl={`/projects/${project.id}/reports/created-vs-resolved?days=7`}
                                />
                            ),
                        },
                        {
                            id: 'catalog',
                            title: t('projectWidgets.catalog'),
                            wide: true,
                            content: (
                                <div className="space-y-4">
                                    <ProjectSearch
                                        {...search.controls}
                                        empty={!cards.some((c) => search.matches(c.title, c.desc))}
                                    />
                                    <div className="grid gap-4 md:grid-cols-2">
                                        {cards
                                            .filter((c) => search.matches(c.title, c.desc))
                                            .map((c) => {
                                                const Icon = c.icon;
                                                return (
                                                    <Link key={c.href} href={c.href} data-testid={c.testId}>
                                                        <Card className="h-full transition-colors hover:border-[var(--accent-primary)] hover:bg-[var(--bg-surface)]">
                                                            <CardHeader className="flex flex-row items-start gap-3">
                                                                <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-[var(--accent-subtle)] text-[var(--accent-fg)]">
                                                                    <Icon className="h-5 w-5" />
                                                                </span>
                                                                <div>
                                                                    <CardTitle className="text-base">
                                                                        {c.title}
                                                                    </CardTitle>
                                                                    <CardDescription className="mt-1">
                                                                        {c.desc}
                                                                    </CardDescription>
                                                                </div>
                                                            </CardHeader>
                                                        </Card>
                                                    </Link>
                                                );
                                            })}
                                    </div>
                                </div>
                            ),
                        },
                    ]}
                />
            </div>
        </ProjectLayout>
    );
}
