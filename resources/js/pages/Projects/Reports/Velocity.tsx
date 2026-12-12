import { Head, Link } from '@inertiajs/react';
import type { EChartsOption } from 'echarts';
import { ArrowLeft } from 'lucide-react';
import { useMemo } from 'react';
import { EChart } from '@/components/charts/EChart';
import { Badge } from '@/components/ui/badge';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { SprintState } from '@/types/board';
import type { Project } from '@/types/org';

interface VelocitySprintRow {
    sprint_id: number;
    sprint_name: string;
    state: SprintState;
    committed_points: number;
    completed_points: number;
    committed_count: number;
    completed_count: number;
}

interface VelocityReport {
    sprints: VelocitySprintRow[];
    average_velocity_points: number;
    average_velocity_count: number;
}

export default function VelocityReportPage({ project, report }: { project: Project; report: VelocityReport }) {
    const { t } = useTranslation();

    const option = useMemo<EChartsOption>(
        () => ({
            tooltip: { trigger: 'axis' },
            legend: { data: [t('agile.reports.committed'), t('agile.reports.completed')], bottom: 0 },
            grid: { left: 48, right: 24, top: 24, bottom: 48 },
            xAxis: {
                type: 'category',
                data: report.sprints.map((s) => s.sprint_name),
            },
            yAxis: { type: 'value', min: 0 },
            series: [
                {
                    name: t('agile.reports.committed'),
                    type: 'bar',
                    data: report.sprints.map((s) => s.committed_points),
                    itemStyle: { color: '#8C9BAB' },
                },
                {
                    name: t('agile.reports.completed'),
                    type: 'bar',
                    data: report.sprints.map((s) => s.completed_points),
                    itemStyle: { color: '#1F845A' },
                },
            ],
        }),
        [report.sprints, t],
    );

    return (
        <ProjectLayout project={project}>
            <Head title={`${project.key} · ${t('agile.reports.velocityTitle')}`} />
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
                        <h1 className="text-2xl font-bold tracking-tight" data-testid="velocity-title">
                            {t('agile.reports.velocityTitle')}
                        </h1>
                    </div>
                    <Badge variant="primary">
                        {t('agile.reports.averageVelocity')}: {report.average_velocity_points} {t('ui.ptsSuffix')}
                    </Badge>
                </div>

                <Card>
                    <CardContent className="pt-5">
                        <EChart option={option} height={360} testId="velocity-chart" />
                    </CardContent>
                </Card>

                <Card className="overflow-hidden">
                    <CardHeader className="py-3 px-4 border-b border-[var(--border-default)]">
                        <CardTitle className="text-sm">{t('ui.sprintBreakdown')}</CardTitle>
                    </CardHeader>
                    <table className="w-full text-left text-xs">
                        <thead className="bg-[var(--bg-surface)] text-[var(--text-muted)] uppercase">
                            <tr>
                                <th className="px-4 py-2">{t('ui.colSprint')}</th>
                                <th className="px-4 py-2">{t('ui.colState')}</th>
                                <th className="px-4 py-2 text-right">{t('agile.reports.committed')}</th>
                                <th className="px-4 py-2 text-right">{t('agile.reports.completed')}</th>
                            </tr>
                        </thead>
                        <tbody className="divide-y divide-[var(--border-subtle)]">
                            {report.sprints.map((s) => (
                                <tr key={s.sprint_id}>
                                    <td className="px-4 py-2 font-semibold">{s.sprint_name}</td>
                                    <td className="px-4 py-2">
                                        <Badge variant="outline" className="text-[10px]">
                                            {s.state}
                                        </Badge>
                                    </td>
                                    <td className="px-4 py-2 text-right font-mono">
                                        {s.committed_points} {t('ui.ptsSuffix')} ({s.committed_count})
                                    </td>
                                    <td className="px-4 py-2 text-right font-mono">
                                        {s.completed_points} {t('ui.ptsSuffix')} ({s.completed_count})
                                    </td>
                                </tr>
                            ))}
                        </tbody>
                    </table>
                </Card>
            </div>
        </ProjectLayout>
    );
}
