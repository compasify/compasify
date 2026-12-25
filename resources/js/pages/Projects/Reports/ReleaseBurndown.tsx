import { router } from '@inertiajs/react';
import type { EChartsOption } from 'echarts';
import { useMemo } from 'react';
import { StatTile } from '@/components/admin/StatTile';
import { bar, useChartFrame } from '@/components/charts/chartPalette';
import { EChart } from '@/components/charts/EChart';
import { REPORTS } from '@/components/reports/reportCatalog';
import { formatNumber } from '@/components/reports/reportData';
import {
    MeasureSelect,
    OptionSelect,
    ReportCard,
    ReportPage,
    ReportTable,
    useSprintState,
} from '@/components/reports/ReportPage';
import { useTranslation } from '@/i18n';
import type { SprintState } from '@/types/board';
import type { Project } from '@/types/org';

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
    options: { id: number; name: string; key: string | null }[];
    sprints: {
        sprint_id: number;
        sprint_name: string;
        state: SprintState;
        completed: number;
        remaining: number;
        added_scope: number;
    }[];
}

const TARGETS = {
    'release-burndown': {
        param: 'version_id',
        select: 'agile.reports.selectRelease',
        empty: 'agile.reports.noReleases',
        action: 'projects.views.releases',
        path: 'releases',
    },
    'epic-burndown': {
        param: 'epic_id',
        select: 'agile.reports.selectEpic',
        empty: 'agile.reports.noEpics',
        action: 'agile.board.goToBacklog',
        path: 'backlog',
    },
} as const;

export function ScopedBurndownView({
    project,
    report,
    slug,
}: {
    project: Project;
    report: ScopedBurndownReport;
    slug: keyof typeof TARGETS;
}) {
    const { t, locale } = useTranslation();
    const stateLabel = useSprintState();
    const { palette, base, category, value } = useChartFrame();
    const target = TARGETS[slug];
    const number = (amount: number) => formatNumber(amount, locale);

    const navigate = (targetId: string, metric: string) =>
        router.get(
            `/projects/${project.id}/reports/${slug}`,
            { [target.param]: targetId, metric },
            { preserveState: true, preserveScroll: true, replace: true },
        );

    const option = useMemo<EChartsOption>(() => {
        const segment = (color: string) => ({
            ...bar(color),
            stack: 'scope',
            itemStyle: { color, borderColor: palette.surface, borderWidth: 1 },
        });
        return {
            ...base,
            xAxis: { ...category, data: report.sprints.map((sprint) => sprint.sprint_name) },
            yAxis: value,
            series: [
                {
                    ...segment(palette.green),
                    name: t('agile.reports.completedWork'),
                    data: report.sprints.map((sprint) => sprint.completed),
                },
                {
                    ...segment(palette.blue),
                    name: t('agile.reports.actualRemaining'),
                    data: report.sprints.map((sprint) => sprint.remaining),
                },
            ],
        };
    }, [base, category, palette, report.sprints, t, value]);

    return (
        <ReportPage
            project={project}
            slug={slug}
            titleTestId={`${slug}-title`}
            controls={
                report.target_id !== null && (
                    <>
                        <OptionSelect
                            label={t(target.select)}
                            value={String(report.target_id)}
                            onChange={(id) => navigate(id, report.metric)}
                            className="w-56"
                            options={report.options.map((entry) => ({
                                value: String(entry.id),
                                label: entry.key ? `${entry.key} · ${entry.name}` : entry.name,
                            }))}
                        />
                        <MeasureSelect
                            value={report.metric}
                            onChange={(metric) => navigate(String(report.target_id), metric)}
                        />
                    </>
                )
            }
            empty={
                report.target_id !== null
                    ? undefined
                    : {
                          title: t(target.empty),
                          action: { label: t(target.action), href: `/projects/${project.id}/${target.path}` },
                      }
            }
            stats={
                <>
                    <StatTile label={t('agile.reports.totalScope')} value={number(report.total_scope)} />
                    <StatTile
                        label={t('agile.reports.completedWork')}
                        value={number(report.completed_scope)}
                        hint={
                            report.total_scope > 0
                                ? `${Math.round((report.completed_scope / report.total_scope) * 100)}%`
                                : undefined
                        }
                    />
                    <StatTile label={t('agile.reports.actualRemaining')} value={number(report.remaining_scope)} />
                    <StatTile
                        label={t('agile.reports.forecastSprints')}
                        value={
                            report.predicted_sprints_remaining === null
                                ? '—'
                                : number(report.predicted_sprints_remaining)
                        }
                        hint={
                            report.average_velocity > 0
                                ? t('agile.reports.perSprint', { count: number(report.average_velocity) })
                                : t('agile.reports.noForecast')
                        }
                    />
                </>
            }
            csv={() => [
                [
                    t('ui.colSprint'),
                    t('ui.colState'),
                    t('agile.reports.completedWork'),
                    t('agile.reports.actualRemaining'),
                ],
                ...report.sprints.map((sprint) => [
                    sprint.sprint_name,
                    stateLabel(sprint.state),
                    sprint.completed,
                    sprint.remaining,
                ]),
            ]}
        >
            <ReportCard title={report.target_name}>
                {report.sprints.length ? (
                    <EChart option={option} height={360} testId={`${slug}-chart`} label={t(REPORTS[slug].title)} />
                ) : (
                    <p role="status" className="py-12 text-center text-sm text-[var(--text-muted)]">
                        {t('agile.reports.noSprints')}
                    </p>
                )}
            </ReportCard>
            {report.sprints.length > 0 && (
                <ReportCard title={t('ui.sprintBreakdown')} flush>
                    <ReportTable
                        rows={report.sprints}
                        rowKey={(sprint) => sprint.sprint_id}
                        columns={[
                            { title: t('ui.colSprint'), cell: (sprint) => sprint.sprint_name },
                            { title: t('ui.colState'), cell: (sprint) => stateLabel(sprint.state) },
                            {
                                title: t('agile.reports.completedWork'),
                                align: 'right',
                                cell: (sprint) => number(sprint.completed),
                            },
                            {
                                title: t('agile.reports.actualRemaining'),
                                align: 'right',
                                cell: (sprint) => number(sprint.remaining),
                            },
                        ]}
                    />
                </ReportCard>
            )}
        </ReportPage>
    );
}

export default function ReleaseBurndownPage({ project, report }: { project: Project; report: ScopedBurndownReport }) {
    return <ScopedBurndownView project={project} report={report} slug="release-burndown" />;
}
