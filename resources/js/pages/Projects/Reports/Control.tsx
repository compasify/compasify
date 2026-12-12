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
import type { Project } from '@/types/org';

interface ControlPoint {
    issue_id: number;
    key: string;
    summary: string;
    resolved_date: string;
    cycle_time_days: number;
    lead_time_days: number;
    rolling_avg_days: number;
}

interface ControlReport {
    days: number;
    mean_cycle_days: number;
    median_cycle_days: number;
    points: ControlPoint[];
}

export default function ControlReportPage({ project, report }: { project: Project; report: ControlReport }) {
    const { t } = useTranslation();

    const option = useMemo<EChartsOption>(
        () => ({
            tooltip: { trigger: 'axis' },
            legend: { data: [t('agile.reports.cycleTime'), t('agile.reports.rollingAvg')], bottom: 0 },
            grid: { left: 48, right: 24, top: 24, bottom: 48 },
            xAxis: {
                type: 'category',
                data: report.points.map((p) => p.key),
            },
            yAxis: { type: 'value', min: 0 },
            series: [
                {
                    name: t('agile.reports.cycleTime'),
                    type: 'scatter',
                    symbolSize: 10,
                    data: report.points.map((p) => p.cycle_time_days),
                    itemStyle: { color: '#0C66E4' },
                },
                {
                    name: t('agile.reports.rollingAvg'),
                    type: 'line',
                    smooth: true,
                    data: report.points.map((p) => p.rolling_avg_days),
                    lineStyle: { color: '#E56910', width: 2 },
                    itemStyle: { color: '#E56910' },
                },
            ],
        }),
        [report.points, t],
    );

    return (
        <ProjectLayout project={project}>
            <Head title={`${project.key} · ${t('agile.reports.controlTitle')}`} />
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
                        <h1 className="text-2xl font-bold tracking-tight" data-testid="control-title">
                            {t('agile.reports.controlTitle')}
                        </h1>
                    </div>

                    <div className="flex items-center gap-2">
                        <Badge variant="primary">
                            {t('agile.reports.meanCycle')}: {report.mean_cycle_days}d
                        </Badge>
                        <Badge variant="outline">
                            {t('agile.reports.medianCycle')}: {report.median_cycle_days}d
                        </Badge>
                        <Select
                            value={String(report.days)}
                            onValueChange={(d) =>
                                router.get(
                                    `/projects/${project.id}/reports/control`,
                                    { days: Number(d) },
                                    { replace: true },
                                )
                            }
                        >
                            <SelectTrigger className="w-32 h-8 text-xs">
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                <SelectItem value="30">{t('ui.days30')}</SelectItem>
                                <SelectItem value="90">{t('ui.days90')}</SelectItem>
                                <SelectItem value="180">{t('ui.days180')}</SelectItem>
                            </SelectContent>
                        </Select>
                    </div>
                </div>

                <Card>
                    <CardContent className="pt-5">
                        <EChart option={option} height={360} testId="control-chart" />
                    </CardContent>
                </Card>

                {report.points.length > 0 && (
                    <Card className="overflow-hidden">
                        <CardHeader className="py-3 px-4 border-b border-[var(--border-default)]">
                            <CardTitle className="text-sm">{t('ui.completedIssuesLabel')}</CardTitle>
                        </CardHeader>
                        <table className="w-full text-left text-xs">
                            <thead className="bg-[var(--bg-surface)] text-[var(--text-muted)] uppercase">
                                <tr>
                                    <th className="px-4 py-2">{t('ui.colIssue')}</th>
                                    <th className="px-4 py-2">{t('globalCreate.summaryLabel')}</th>
                                    <th className="px-4 py-2 text-right">{t('agile.reports.cycleTime')}</th>
                                    <th className="px-4 py-2 text-right">{t('agile.reports.leadTime')}</th>
                                </tr>
                            </thead>
                            <tbody className="divide-y divide-[var(--border-subtle)]">
                                {report.points.map((p) => (
                                    <tr key={p.issue_id}>
                                        <td className="px-4 py-2 font-mono font-semibold text-[var(--accent-fg)]">
                                            <Link href={`/browse/${p.key}`} className="hover:underline">
                                                {p.key}
                                            </Link>
                                        </td>
                                        <td className="px-4 py-2">{p.summary}</td>
                                        <td className="px-4 py-2 text-right font-mono">{p.cycle_time_days}d</td>
                                        <td className="px-4 py-2 text-right font-mono">{p.lead_time_days}d</td>
                                    </tr>
                                ))}
                            </tbody>
                        </table>
                    </Card>
                )}
            </div>
        </ProjectLayout>
    );
}
