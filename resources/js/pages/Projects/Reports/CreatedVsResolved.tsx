import { Head, Link, router } from '@inertiajs/react';
import type { EChartsOption } from 'echarts';
import { ArrowLeft } from 'lucide-react';
import { useMemo } from 'react';
import { EChart } from '@/components/charts/EChart';
import { Badge } from '@/components/ui/badge';
import { Card, CardContent } from '@/components/ui/card';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { Project } from '@/types/org';

interface CreatedResolvedPoint {
    date: string;
    created: number;
    resolved: number;
    cumulative_unresolved: number;
}

interface CreatedVsResolvedReport {
    days: number;
    total_created: number;
    total_resolved: number;
    series: CreatedResolvedPoint[];
}

export default function CreatedVsResolvedReportPage({
    project,
    report,
}: {
    project: Project;
    report: CreatedVsResolvedReport;
}) {
    const { t } = useTranslation();

    const option = useMemo<EChartsOption>(
        () => ({
            tooltip: { trigger: 'axis' },
            legend: {
                data: [
                    t('agile.reports.createdSeries'),
                    t('agile.reports.resolvedSeries'),
                    t('agile.reports.unresolvedSeries'),
                ],
                bottom: 0,
            },
            grid: { left: 48, right: 48, top: 24, bottom: 48 },
            xAxis: { type: 'category', data: report.series.map((p) => p.date) },
            yAxis: [
                { type: 'value', min: 0 },
                { type: 'value', min: 0 },
            ],
            series: [
                {
                    name: t('agile.reports.createdSeries'),
                    type: 'line',
                    data: report.series.map((p) => p.created),
                    itemStyle: { color: '#C9372C' },
                },
                {
                    name: t('agile.reports.resolvedSeries'),
                    type: 'line',
                    data: report.series.map((p) => p.resolved),
                    itemStyle: { color: '#1F845A' },
                },
                {
                    name: t('agile.reports.unresolvedSeries'),
                    type: 'bar',
                    yAxisIndex: 1,
                    data: report.series.map((p) => p.cumulative_unresolved),
                    itemStyle: { color: 'rgba(12, 102, 228, 0.25)' },
                },
            ],
        }),
        [report.series, t],
    );

    return (
        <ProjectLayout project={project}>
            <Head title={`${project.key} · ${t('agile.reports.createdResolvedTitle')}`} />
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
                        <h1 className="text-2xl font-bold tracking-tight" data-testid="created-resolved-title">
                            {t('agile.reports.createdResolvedTitle')}
                        </h1>
                    </div>

                    <div className="flex items-center gap-2">
                        <Badge variant="danger">
                            {t('agile.reports.createdSeries')}: {report.total_created}
                        </Badge>
                        <Badge variant="success">
                            {t('agile.reports.resolvedSeries')}: {report.total_resolved}
                        </Badge>
                        <Select
                            value={String(report.days)}
                            onValueChange={(d) =>
                                router.get(
                                    `/projects/${project.id}/reports/created-vs-resolved`,
                                    { days: Number(d) },
                                    { replace: true },
                                )
                            }
                        >
                            <SelectTrigger className="w-32 h-8 text-xs">
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                <SelectItem value="7">{t('projectWidgets.weekly')}</SelectItem>
                                <SelectItem value="14">{t('ui.days14')}</SelectItem>
                                <SelectItem value="30">{t('ui.days30')}</SelectItem>
                                <SelectItem value="60">{t('ui.days60')}</SelectItem>
                                <SelectItem value="90">{t('ui.days90')}</SelectItem>
                            </SelectContent>
                        </Select>
                    </div>
                </div>

                <Card>
                    <CardContent className="pt-5">
                        {report.series.some(
                            (point) => point.created || point.resolved || point.cumulative_unresolved,
                        ) ? (
                            <EChart option={option} height={380} testId="created-resolved-chart" />
                        ) : (
                            <p role="status" className="py-8 text-center text-sm text-[var(--text-muted)]">
                                {t('projects.summaryPage.noData')}
                            </p>
                        )}
                    </CardContent>
                </Card>
            </div>
        </ProjectLayout>
    );
}
