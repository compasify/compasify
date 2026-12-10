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

interface BurndownPoint {
    date: string;
    ideal: number;
    actual: number | null;
}

interface ScopeCreepItem {
    date: string;
    occurred_at: string;
    issue_id: number;
    issue_key: string;
    event_type: string;
    delta_points: number;
}

interface BurndownReport {
    sprint: SprintDto | null;
    sprints: SprintDto[];
    metric: string;
    initial_scope: number;
    remaining_scope: number;
    series: BurndownPoint[];
    scope_events: ScopeCreepItem[];
}

export default function BurndownReportPage({ project, report }: { project: Project; report: BurndownReport }) {
    const { t } = useTranslation();

    const navigate = (sprintId: string, metric: string) => {
        router.get(
            `/projects/${project.id}/reports/burndown`,
            { sprint_id: sprintId, metric },
            { preserveState: true, replace: true },
        );
    };

    const option = useMemo<EChartsOption>(
        () => ({
            tooltip: { trigger: 'axis' },
            legend: { data: [t('m2.reports.idealRemaining'), t('m2.reports.actualRemaining')], bottom: 0 },
            grid: { left: 48, right: 24, top: 24, bottom: 48 },
            xAxis: {
                type: 'category',
                data: report.series.map((p) => p.date),
            },
            yAxis: {
                type: 'value',
                min: 0,
            },
            series: [
                {
                    name: t('m2.reports.idealRemaining'),
                    type: 'line',
                    data: report.series.map((p) => p.ideal),
                    lineStyle: { type: 'dashed', width: 2, color: '#8C9BAB' },
                    itemStyle: { color: '#8C9BAB' },
                    symbol: 'none',
                },
                {
                    name: t('m2.reports.actualRemaining'),
                    type: 'line',
                    data: report.series.map((p) => p.actual),
                    lineStyle: { width: 3, color: '#0C66E4' },
                    itemStyle: { color: '#0C66E4' },
                    areaStyle: { color: 'rgba(12, 102, 228, 0.08)' },
                    connectNulls: false,
                },
            ],
        }),
        [report.series, t],
    );

    return (
        <ProjectLayout project={project}>
            <Head title={`${project.key} · ${t('m2.reports.burndownTitle')}`} />
            <div className="space-y-5">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div>
                        <Link
                            href={`/projects/${project.id}/reports`}
                            className="inline-flex items-center gap-1 text-xs text-[var(--text-muted)] hover:underline"
                        >
                            <ArrowLeft className="h-3.5 w-3.5" />
                            <span>{t('m2.reports.title')}</span>
                        </Link>
                        <h1 className="text-2xl font-bold tracking-tight" data-testid="burndown-title">
                            {t('m2.reports.burndownTitle')}
                        </h1>
                    </div>

                    <div className="flex items-center gap-2">
                        {report.sprints.length > 0 && (
                            <Select
                                value={report.sprint ? String(report.sprint.id) : ''}
                                onValueChange={(sid) => navigate(sid, report.metric)}
                            >
                                <SelectTrigger className="w-48 h-8 text-xs">
                                    <SelectValue placeholder={t('m2.reports.selectSprint')} />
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
                                <SelectItem value="points">{t('m2.reports.metricPoints')}</SelectItem>
                                <SelectItem value="count">{t('m2.reports.metricCount')}</SelectItem>
                            </SelectContent>
                        </Select>
                    </div>
                </div>

                <Card>
                    <CardHeader className="py-3 px-4 flex flex-row items-center justify-between">
                        <CardTitle className="text-sm">
                            {report.sprint?.name ?? t('m5Extra.noSprintsAvailable')}
                        </CardTitle>
                        <div className="flex gap-3 text-xs text-[var(--text-muted)]">
                            <span>
                                {t('m5Extra.burndownInitial')} {report.initial_scope}
                            </span>
                            <span>
                                {t('m5Extra.burndownRemaining')} {report.remaining_scope}
                            </span>
                        </div>
                    </CardHeader>
                    <CardContent>
                        <EChart option={option} height={360} testId="burndown-chart" />
                    </CardContent>
                </Card>

                {report.scope_events.length > 0 && (
                    <Card>
                        <CardHeader className="py-3 px-4 border-b border-[var(--border-default)]">
                            <CardTitle className="text-sm">{t('m2.reports.scopeCreepTitle')}</CardTitle>
                        </CardHeader>
                        <CardContent className="p-0">
                            <table className="w-full text-left text-xs">
                                <thead className="bg-[var(--bg-surface)] text-[var(--text-muted)] uppercase">
                                    <tr>
                                        <th className="px-4 py-2">{t('m5Extra.colDate')}</th>
                                        <th className="px-4 py-2">{t('m5Extra.colIssue')}</th>
                                        <th className="px-4 py-2">{t('m5Extra.colEvent')}</th>
                                        <th className="px-4 py-2 text-right">{t('m5Extra.colDelta')}</th>
                                    </tr>
                                </thead>
                                <tbody className="divide-y divide-[var(--border-subtle)]">
                                    {report.scope_events.map((ev, i) => (
                                        <tr key={`${ev.issue_id}-${i}`}>
                                            <td className="px-4 py-2 font-mono">{ev.date}</td>
                                            <td className="px-4 py-2 font-mono font-semibold text-[var(--accent-fg)]">
                                                <Link href={`/browse/${ev.issue_key}`} className="hover:underline">
                                                    {ev.issue_key}
                                                </Link>
                                            </td>
                                            <td className="px-4 py-2">
                                                <Badge variant="outline" className="text-[10px]">
                                                    {ev.event_type}
                                                </Badge>
                                            </td>
                                            <td className="px-4 py-2 text-right font-mono">
                                                {ev.delta_points >= 0 ? `+${ev.delta_points}` : ev.delta_points}
                                            </td>
                                        </tr>
                                    ))}
                                </tbody>
                            </table>
                        </CardContent>
                    </Card>
                )}
            </div>
        </ProjectLayout>
    );
}
