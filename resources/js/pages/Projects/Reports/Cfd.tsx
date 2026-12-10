import { Head, Link, router } from '@inertiajs/react';
import type { EChartsOption } from 'echarts';
import { ArrowLeft } from 'lucide-react';
import { useMemo } from 'react';
import { EChart } from '@/components/charts/EChart';
import { Card, CardContent } from '@/components/ui/card';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { Project } from '@/types/org';

interface CfdPoint {
    date: string;
    to_do: number;
    in_progress: number;
    done: number;
}

export default function CfdReportPage({
    project,
    report,
}: {
    project: Project;
    report: { days: number; series: CfdPoint[] };
}) {
    const { t } = useTranslation();

    const option = useMemo<EChartsOption>(
        () => ({
            tooltip: { trigger: 'axis' },
            legend: {
                data: [t('m5Extra.statusDone'), t('m5Extra.statusInProgress'), t('m5Extra.statusToDo')],
                bottom: 0,
            },
            grid: { left: 48, right: 24, top: 24, bottom: 48 },
            xAxis: { type: 'category', data: report.series.map((p) => p.date) },
            yAxis: { type: 'value', min: 0 },
            series: [
                {
                    name: t('m5Extra.statusDone'),
                    type: 'line',
                    stack: 'total',
                    areaStyle: {},
                    data: report.series.map((p) => p.done),
                    itemStyle: { color: '#1F845A' },
                },
                {
                    name: t('m5Extra.statusInProgress'),
                    type: 'line',
                    stack: 'total',
                    areaStyle: {},
                    data: report.series.map((p) => p.in_progress),
                    itemStyle: { color: '#0C66E4' },
                },
                {
                    name: t('m5Extra.statusToDo'),
                    type: 'line',
                    stack: 'total',
                    areaStyle: {},
                    data: report.series.map((p) => p.to_do),
                    itemStyle: { color: '#8C9BAB' },
                },
            ],
        }),
        [report.series, t],
    );

    return (
        <ProjectLayout project={project}>
            <Head title={`${project.key} · ${t('m2.reports.cfdTitle')}`} />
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
                        <h1 className="text-2xl font-bold tracking-tight" data-testid="cfd-title">
                            {t('m2.reports.cfdTitle')}
                        </h1>
                    </div>

                    <Select
                        value={String(report.days)}
                        onValueChange={(d) =>
                            router.get(`/projects/${project.id}/reports/cfd`, { days: Number(d) }, { replace: true })
                        }
                    >
                        <SelectTrigger className="w-36 h-8 text-xs">
                            <SelectValue />
                        </SelectTrigger>
                        <SelectContent>
                            <SelectItem value="14">{t('m5Extra.days14')}</SelectItem>
                            <SelectItem value="30">{t('m5Extra.days30')}</SelectItem>
                            <SelectItem value="60">{t('m5Extra.days60')}</SelectItem>
                            <SelectItem value="90">{t('m5Extra.days90')}</SelectItem>
                        </SelectContent>
                    </Select>
                </div>

                <Card>
                    <CardContent className="pt-5">
                        <EChart option={option} height={380} testId="cfd-chart" />
                    </CardContent>
                </Card>
            </div>
        </ProjectLayout>
    );
}
