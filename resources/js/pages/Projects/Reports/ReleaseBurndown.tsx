import { Head, Link, router } from '@inertiajs/react';
import type { EChartsOption } from 'echarts';
import { ArrowLeft } from 'lucide-react';
import { useMemo } from 'react';
import { EChart } from '@/components/charts/EChart';
import { Badge } from '@/components/ui/badge';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { type TranslationKey, useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { Project } from '@/types/org';

interface ScopedBurndownSprintRow {
    sprint_id: number;
    sprint_name: string;
    state: string;
    completed: number;
    remaining: number;
    added_scope: number;
}

interface ScopedBurndownOption {
    id: number;
    name: string;
    key: string | null;
}

export interface ScopedBurndownReport {
    target_kind: string;
    target_id: number | null;
    target_name: string | null;
    metric: string;
    total_scope: number;
    completed_scope: number;
    remaining_scope: number;
    average_velocity: number;
    predicted_sprints_remaining: number | null;
    options: ScopedBurndownOption[];
    sprints: ScopedBurndownSprintRow[];
}

export function ScopedBurndownView({
    project,
    report,
    routeSlug,
    queryParam,
    titleKey,
    selectLabelKey,
}: {
    project: Project;
    report: ScopedBurndownReport;
    routeSlug: 'release-burndown' | 'epic-burndown';
    queryParam: 'version_id' | 'epic_id';
    titleKey: TranslationKey;
    selectLabelKey: TranslationKey;
}) {
    const { t } = useTranslation();

    const navigate = (targetId: string, metric: string) => {
        router.get(
            `/projects/${project.id}/reports/${routeSlug}`,
            { [queryParam]: targetId, metric },
            { preserveState: true, replace: true },
        );
    };

    const option = useMemo<EChartsOption>(
        () => ({
            tooltip: { trigger: 'axis' },
            legend: {
                data: [t('agile.reports.completedWork'), t('agile.reports.actualRemaining')],
                bottom: 0,
            },
            grid: { left: 48, right: 24, top: 24, bottom: 48 },
            xAxis: { type: 'category', data: report.sprints.map((s) => s.sprint_name) },
            yAxis: { type: 'value', min: 0 },
            series: [
                {
                    name: t('agile.reports.completedWork'),
                    type: 'bar',
                    stack: 'scope',
                    data: report.sprints.map((s) => s.completed),
                    itemStyle: { color: '#1F845A' },
                },
                {
                    name: t('agile.reports.actualRemaining'),
                    type: 'bar',
                    stack: 'scope',
                    data: report.sprints.map((s) => s.remaining),
                    itemStyle: { color: '#0C66E4' },
                },
            ],
        }),
        [report.sprints, t],
    );

    return (
        <ProjectLayout project={project}>
            <Head title={`${project.key} · ${t(titleKey)}`} />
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
                        <h1 className="text-2xl font-bold tracking-tight" data-testid={`${routeSlug}-title`}>
                            {t(titleKey)}
                        </h1>
                    </div>

                    <div className="flex items-center gap-2">
                        {report.options.length > 0 && (
                            <Select
                                value={report.target_id ? String(report.target_id) : ''}
                                onValueChange={(id) => navigate(id, report.metric)}
                            >
                                <SelectTrigger className="w-56 h-8 text-xs">
                                    <SelectValue placeholder={t(selectLabelKey)} />
                                </SelectTrigger>
                                <SelectContent>
                                    {report.options.map((opt) => (
                                        <SelectItem key={opt.id} value={String(opt.id)}>
                                            {opt.key ? `${opt.key} · ${opt.name}` : opt.name}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        )}
                        <Select
                            value={report.metric}
                            onValueChange={(m) => navigate(report.target_id ? String(report.target_id) : '', m)}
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

                <div className="grid gap-4 sm:grid-cols-4">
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
                    <Card>
                        <CardContent className="p-4">
                            <p className="text-xs text-[var(--text-muted)]">{t('agile.reports.actualRemaining')}</p>
                            <p className="text-2xl font-bold text-[#0C66E4]">{report.remaining_scope}</p>
                        </CardContent>
                    </Card>
                    <Card>
                        <CardContent className="p-4">
                            <p className="text-xs text-[var(--text-muted)]">{t('agile.reports.forecastSprints')}</p>
                            <div className="flex items-center gap-2 mt-0.5">
                                <p className="text-2xl font-bold">
                                    {report.predicted_sprints_remaining !== null
                                        ? report.predicted_sprints_remaining
                                        : '—'}
                                </p>
                                {report.average_velocity > 0 && (
                                    <Badge variant="outline" className="text-[10px]">
                                        {report.average_velocity}/sp
                                    </Badge>
                                )}
                            </div>
                        </CardContent>
                    </Card>
                </div>

                <Card>
                    <CardHeader>
                        <CardTitle className="text-base">{report.target_name ?? t('agile.reports.noData')}</CardTitle>
                    </CardHeader>
                    <CardContent>
                        {report.sprints.length > 0 ? (
                            <EChart option={option} className="h-[360px] w-full" />
                        ) : (
                            <p className="py-12 text-center text-sm text-[var(--text-muted)]">
                                {t('agile.reports.noData')}
                            </p>
                        )}
                    </CardContent>
                </Card>
            </div>
        </ProjectLayout>
    );
}

export default function ReleaseBurndownPage({ project, report }: { project: Project; report: ScopedBurndownReport }) {
    return (
        <ScopedBurndownView
            project={project}
            report={report}
            routeSlug="release-burndown"
            queryParam="version_id"
            titleKey="agile.reports.releaseBurndownTitle"
            selectLabelKey="agile.reports.selectRelease"
        />
    );
}
