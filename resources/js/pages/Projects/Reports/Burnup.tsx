import { Head, Link, router } from '@inertiajs/react';
import type { EChartsOption } from 'echarts';
import { ArrowLeft } from 'lucide-react';
import { useMemo } from 'react';
import { EChart } from '@/components/charts/EChart';
import { Badge } from '@/components/ui/badge';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { SprintDto } from '@/types/board';
import type { Project } from '@/types/org';

interface BurnupPoint {
    date: string;
    total_scope: number;
    completed: number | null;
    ideal_completed: number;
}

interface ScopeCreepItem {
    date: string;
    occurred_at: string;
    issue_id: number;
    issue_key: string;
    event_type: string;
    delta_points: number;
}

interface BurnupReport {
    sprint: SprintDto | null;
    sprints: SprintDto[];
    metric: string;
    total_scope: number;
    completed_scope: number;
    series: BurnupPoint[];
    scope_events: ScopeCreepItem[];
}

export default function BurnupReportPage({ project, report }: { project: Project; report: BurnupReport }) {
    const { t } = useTranslation();

    const navigate = (sprintId: string, metric: string) => {
        router.get(
            `/projects/${project.id}/reports/burnup`,
            { sprint_id: sprintId, metric },
            { preserveState: true, replace: true },
        );
    };

    const option = useMemo<EChartsOption>(
        () => ({
            tooltip: { trigger: 'axis' },
            legend: {
                data: [
                    t('agile.reports.totalScope'),
                    t('agile.reports.completedWork'),
                    t('agile.reports.idealProgress'),
                ],
                bottom: 0,
            },
            grid: { left: 48, right: 24, top: 24, bottom: 48 },
            xAxis: { type: 'category', data: report.series.map((p) => p.date) },
            yAxis: { type: 'value', min: 0 },
            series: [
                {
                    name: t('agile.reports.totalScope'),
                    type: 'line',
                    step: 'end',
                    data: report.series.map((p) => p.total_scope),
                    lineStyle: { width: 2.5, color: '#E56910' },
                    itemStyle: { color: '#E56910' },
                },
                {
                    name: t('agile.reports.completedWork'),
                    type: 'line',
                    data: report.series.map((p) => p.completed),
                    lineStyle: { width: 3, color: '#1F845A' },
                    itemStyle: { color: '#1F845A' },
                    areaStyle: { color: 'rgba(31, 132, 90, 0.12)' },
                    connectNulls: false,
                },
                {
                    name: t('agile.reports.idealProgress'),
                    type: 'line',
                    data: report.series.map((p) => p.ideal_completed),
                    lineStyle: { type: 'dashed', width: 2, color: '#8C9BAB' },
                    itemStyle: { color: '#8C9BAB' },
                    symbol: 'none',
                },
            ],
        }),
        [report.series, t],
    );

    return (
        <ProjectLayout project={project}>
            <Head title={`${project.key} · ${t('agile.reports.burnupTitle')}`} />
            <div className="space-y-5">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div>
                        <Link
                            href={`/projects/${project.id}/reports`}
                            className="inline-flex items-center gap-1 text-xs text-[var(--text-muted)] hover:underline"
                        >
                            <ArrowLeft className="h-3.5 w-3.5" />
                            <span>{t('agile.reports.title')}</span>
                        </Link>
                        <h1 className="text-2xl font-bold tracking-tight" data-testid="burnup-title">
                            {t('agile.reports.burnupTitle')}
                        </h1>
                    </div>

                    <div className="flex items-center gap-2">
                        {report.sprints.length > 0 && (
                            <Select
                                value={report.sprint ? String(report.sprint.id) : ''}
                                onValueChange={(sid) => navigate(sid, report.metric)}
                            >
                                <SelectTrigger className="w-48 h-8 text-xs">
                                    <SelectValue placeholder={t('agile.reports.selectSprint')} />
                                </SelectTrigger>
                                <SelectContent>
                                    {report.sprints.map((sp) => (
                                        <SelectItem key={sp.id} value={String(sp.id)}>
                                            {sp.name} ({sp.state})
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        )}
                        <Select
                            value={report.metric}
                            onValueChange={(m) => navigate(report.sprint ? String(report.sprint.id) : '', m)}
                        >
                            <SelectTrigger className="w-36 h-8 text-xs">
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                <SelectItem value="points">{t('agile.reports.storyPoints')}</SelectItem>
                                <SelectItem value="count">{t('agile.reports.issueCount')}</SelectItem>
                            </SelectContent>
                        </Select>
                    </div>
                </div>

                <div className="grid gap-4 sm:grid-cols-2">
                    <Card>
                        <CardContent className="p-4">
                            <p className="text-xs text-[var(--text-muted)]">{t('agile.reports.totalScope')}</p>
                            <p className="text-2xl font-bold">{report.total_scope}</p>
                        </CardContent>
                    </Card>
                    <Card>
                        <CardContent className="p-4">
                            <p className="text-xs text-[var(--text-muted)]">{t('agile.reports.completedWork')}</p>
                            <p className="text-2xl font-bold text-[#1F845A]">{report.completed_scope}</p>
                        </CardContent>
                    </Card>
                </div>

                <Card>
                    <CardHeader>
                        <CardTitle className="text-base">
                            {report.sprint?.name ?? t('agile.reports.noSprints')}
                        </CardTitle>
                    </CardHeader>
                    <CardContent>
                        {report.series.length > 0 ? (
                            <EChart option={option} className="h-[360px] w-full" />
                        ) : (
                            <p className="py-12 text-center text-sm text-[var(--text-muted)]">
                                {t('agile.reports.noData')}
                            </p>
                        )}
                    </CardContent>
                </Card>

                {report.scope_events.length > 0 && (
                    <Card>
                        <CardHeader>
                            <CardTitle className="text-base">{t('agile.reports.scopeChanges')}</CardTitle>
                        </CardHeader>
                        <CardContent className="space-y-2">
                            {report.scope_events.map((ev, i) => (
                                <div
                                    key={`${ev.issue_id}-${ev.occurred_at}-${i}`}
                                    className="flex items-center justify-between text-xs border-b border-[var(--border-subtle)] pb-1.5 last:border-0"
                                >
                                    <div className="flex items-center gap-2">
                                        <span className="font-mono text-[var(--text-muted)]">{ev.date}</span>
                                        <Link href={`/browse/${ev.issue_key}`} className="font-medium hover:underline">
                                            {ev.issue_key}
                                        </Link>
                                        <Badge variant="outline" className="text-[10px]">
                                            {ev.event_type}
                                        </Badge>
                                    </div>
                                    <span className={ev.delta_points >= 0 ? 'text-amber-600' : 'text-emerald-600'}>
                                        {ev.delta_points >= 0 ? `+${ev.delta_points}` : ev.delta_points}
                                    </span>
                                </div>
                            ))}
                        </CardContent>
                    </Card>
                )}
            </div>
        </ProjectLayout>
    );
}
