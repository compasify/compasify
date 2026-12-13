import { Link } from '@inertiajs/react';
import { useTranslation } from '@/i18n';
import { portfolioInsights } from '@/lib/views/portfolio';
import type { Dependency, PlanningTask, ScheduleResult } from '@/lib/views/scheduling';

interface Props {
    visible: PlanningTask[];
    dependencies: Dependency[];
    ignored: ReadonlySet<Dependency>;
    schedule: ScheduleResult | undefined;
    scheduleIds: ReadonlyMap<number, number>;
    error: boolean;
}

function IssueLink({ issue }: { issue: PlanningTask }) {
    return (
        <Link href={`/browse/${issue.key}`} className="hover:underline">
            <strong>{issue.key}</strong> · {issue.summary}
        </Link>
    );
}

export function PortfolioInsights({ visible, dependencies, ignored, schedule, scheduleIds, error }: Props) {
    const { t, locale } = useTranslation();
    const { crossProject, critical } = portfolioInsights(visible, dependencies, schedule, scheduleIds);
    const crossProjectLabel = locale === 'vi' ? 'Phụ thuộc liên dự án' : 'Cross-project dependencies';
    const criticalHint =
        locale === 'vi'
            ? 'Đường găng tính trên toàn bộ lịch bạn được xem. Danh sách chỉ hiện công việc khớp bộ lọc.'
            : 'The critical path uses the full schedule you can access. This list shows only issues matching the current filters.';
    const panel = 'min-w-0 rounded-md border border-[var(--border-default)] bg-[var(--bg-canvas)]';
    const summary = 'cursor-pointer px-3 py-2 font-medium hover:bg-[var(--bg-hover)]';
    const results = 'max-h-60 space-y-2 overflow-y-auto border-t border-[var(--border-default)] p-3';
    return (
        <div className="grid gap-2 lg:grid-cols-2">
            <details className={panel}>
                <summary className={summary}>
                    {crossProjectLabel} ({crossProject.length})
                </summary>
                <ul className={results}>
                    {crossProject.map(({ edge, from, to }) => (
                        <li key={edge.id} className="flex flex-wrap items-baseline gap-x-2">
                            <IssueLink issue={from} />
                            <span aria-hidden="true">→</span>
                            <span className="sr-only">{locale === 'vi' ? 'chặn' : 'blocks'}</span>
                            <IssueLink issue={to} />
                            {ignored.has(edge) && <span className="text-xs text-red-600">{t('planning.cycle')}</span>}
                        </li>
                    ))}
                    {!crossProject.length && <li>{t('common.noResults')}</li>}
                </ul>
            </details>
            <details className={panel}>
                <summary className={summary}>
                    {t('planning.critical')} {schedule && `(${critical.length})`}
                </summary>
                <div className={results}>
                    <p className="text-xs text-[var(--text-muted)]">{criticalHint}</p>
                    {error && <p>{t('planning.failed')}</p>}
                    {!error && !schedule && visible.length > 0 && <p role="status">{t('common.loading')}</p>}
                    {!error && (!visible.length || (schedule && !critical.length)) && <p>{t('common.noResults')}</p>}
                    {critical.length > 0 && (
                        <ul className="space-y-2">
                            {critical.map(({ issue, outcome }) => (
                                <li key={issue.id} className="flex flex-wrap items-baseline justify-between gap-x-2">
                                    <IssueLink issue={issue} />
                                    <span className="whitespace-nowrap text-xs tabular-nums">
                                        {outcome.start.slice(0, 10)} – {outcome.finish.slice(0, 10)}
                                    </span>
                                </li>
                            ))}
                        </ul>
                    )}
                </div>
            </details>
        </div>
    );
}
