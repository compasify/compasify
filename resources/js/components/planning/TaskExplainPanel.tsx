import { Link } from '@inertiajs/react';
import { AlertTriangle, ArrowRight, CalendarClock, CheckCircle2, X } from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';
import type { Explanation, OutlineTask } from '@/lib/views/scheduling';

interface TaskExplainPanelProps {
    task: OutlineTask;
    startExplanation?: Explanation;
    finishExplanation?: Explanation;
    loading: boolean;
    rowsByUid: Map<number, OutlineTask>;
    onClose: () => void;
    onResetConstraint?: (taskId: number) => void;
}

export function TaskExplainPanel({
    task,
    startExplanation,
    finishExplanation,
    loading,
    rowsByUid,
    onClose,
    onResetConstraint,
}: TaskExplainPanelProps) {
    const { t } = useTranslation();
    const primary = startExplanation ?? finishExplanation;
    const isCritical = primary?.late?.critical || primary?.late?.total_slack === 0;

    return (
        <div
            role="region"
            aria-label={t('planning.explainInspectorTitle')}
            className="rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-3.5 text-xs shadow-sm"
        >
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-2">
                <div className="flex flex-wrap items-center gap-2">
                    <CalendarClock className="h-4 w-4 text-[var(--accent-fg)]" />
                    <Link
                        href={`/browse/${task.key}`}
                        className="font-mono font-semibold text-[var(--accent-fg)] hover:underline"
                    >
                        {task.key}
                    </Link>
                    <span className="font-medium text-[var(--text-primary)]">{task.summary}</span>
                    {isCritical && (
                        <Badge variant="danger" className="text-[10px]">
                            {t('planning.critical')}
                        </Badge>
                    )}
                    {task.constraintType && task.constraintType !== 'asap' && (
                        <Badge variant="outline" className="text-[10px] uppercase">
                            {task.constraintType}
                            {task.constraintDate ? ` · ${task.constraintDate}` : ''}
                        </Badge>
                    )}
                </div>
                <div className="flex items-center gap-1.5">
                    {onResetConstraint && task.edit && task.constraintType && task.constraintType !== 'asap' && (
                        <Button
                            type="button"
                            size="sm"
                            variant="outline"
                            className="h-7 text-xs"
                            onClick={() => onResetConstraint(task.id)}
                        >
                            {t('planning.clearConstraint')}
                        </Button>
                    )}
                    <Button
                        type="button"
                        size="icon"
                        variant="ghost"
                        className="h-7 w-7"
                        onClick={onClose}
                        aria-label={t('common.close')}
                    >
                        <X className="h-3.5 w-3.5" />
                    </Button>
                </div>
            </div>

            {loading ? (
                <p className="py-3 text-[var(--text-muted)]">{t('common.loading')}</p>
            ) : (
                <div className="mt-3 grid gap-3 md:grid-cols-2">
                    {[
                        { label: t('planning.start'), data: startExplanation },
                        { label: t('planning.end'), data: finishExplanation },
                    ].map(({ label, data }) => (
                        <div
                            key={label}
                            className="space-y-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-2.5"
                        >
                            <div className="flex items-center justify-between">
                                <span className="font-semibold text-[var(--text-secondary)]">{label}</span>
                                <span className="font-mono font-medium text-[var(--text-primary)]">
                                    {data?.date ?? '—'}
                                </span>
                            </div>
                            {data && (
                                <>
                                    <div className="flex flex-wrap items-center gap-2 text-[11px] text-[var(--text-muted)]">
                                        <span>
                                            {t('planning.slack')}:{' '}
                                            <strong className="text-[var(--text-primary)]">
                                                {Math.round(((data.late.total_slack ?? 0) / 480) * 10) / 10}d
                                            </strong>
                                        </span>
                                        {data.late.free_slack !== undefined && (
                                            <span>
                                                {t('planning.freeSlack')}:{' '}
                                                <strong className="text-[var(--text-primary)]">
                                                    {Math.round(((data.late.free_slack ?? 0) / 480) * 10) / 10}d
                                                </strong>
                                            </span>
                                        )}
                                    </div>
                                    <div className="space-y-1">
                                        <span className="text-[11px] font-medium text-[var(--text-muted)]">
                                            {t('planning.drivingChain')}
                                        </span>
                                        {data.chain.length === 0 ? (
                                            <p className="flex items-center gap-1 text-[11px] text-[var(--text-muted)]">
                                                <CheckCircle2 className="h-3 w-3 text-emerald-500" />
                                                {t('planning.driver.project_start')}
                                            </p>
                                        ) : (
                                            <ol className="space-y-1">
                                                {data.chain.map((step, idx) => {
                                                    const linked = rowsByUid.get(step.uid);
                                                    const driverText = t(`planning.driver.${step.driver.kind}`);
                                                    return (
                                                        <li
                                                            key={`${step.uid}-${idx}`}
                                                            className="flex flex-wrap items-center gap-1.5 rounded bg-[var(--bg-surface)] px-2 py-1"
                                                        >
                                                            {idx > 0 && (
                                                                <ArrowRight className="h-3 w-3 shrink-0 text-[var(--text-muted)]" />
                                                            )}
                                                            {linked ? (
                                                                <Link
                                                                    href={`/browse/${linked.key}`}
                                                                    className="font-mono font-semibold text-[var(--accent-fg)] hover:underline"
                                                                >
                                                                    {linked.key}
                                                                </Link>
                                                            ) : (
                                                                <span className="font-mono">#{step.uid}</span>
                                                            )}
                                                            <span className="text-[var(--text-secondary)]">
                                                                {driverText}
                                                            </span>
                                                            <span className="ml-auto font-mono text-[10px] text-[var(--text-muted)]">
                                                                {step.start.slice(0, 10)}
                                                            </span>
                                                        </li>
                                                    );
                                                })}
                                            </ol>
                                        )}
                                    </div>
                                </>
                            )}
                            {task.levelingDelayMinutes && task.levelingDelayMinutes > 0 ? (
                                <p className="flex items-center gap-1 text-[11px] text-amber-600 dark:text-amber-400">
                                    <AlertTriangle className="h-3 w-3 shrink-0" />
                                    {t('planning.levelingDelayBadge', { minutes: task.levelingDelayMinutes })}
                                </p>
                            ) : null}
                        </div>
                    ))}
                </div>
            )}
        </div>
    );
}
