import { AlertTriangle, CalendarDays, Clock, X } from 'lucide-react';
import { useMemo, useState } from 'react';
import { IssueTypeIcon } from '@/components/icons/JiraIcons';
import { Switch } from '@/components/ui/switch';
import { useDensity } from '@/hooks/useDensity';
import { type TranslationKey, useTranslation } from '@/i18n';
import type { BoardCardLayout, BoardColumnDto, BoardIssueDto } from '@/types/board';
import { CARD_FIELDS, type CardField, daysSince, daysUntil, formatShortDate } from './boardView';

export type BoardPanel = 'insights' | 'view';

const STUCK_DAYS = 7;
const DUE_WINDOW_DAYS = 7;

const FIELD_LABELS: Record<CardField, TranslationKey> = {
    show_key: 'm2.board.fieldKey',
    show_assignee: 'm2.board.fieldAssignee',
    show_priority: 'm2.board.fieldPriority',
    show_story_points: 'm2.board.fieldStoryPoints',
    show_labels: 'm2.board.fieldLabels',
    show_epic: 'm2.board.fieldEpic',
    show_due_date: 'm2.board.fieldDueDate',
};

export function BoardSidePanel({
    variant = 'inline',
    panel,
    onClose,
    issues,
    columns,
    cardLayout,
    onCardFieldChange,
    onResetView,
    onSelectIssue,
}: {
    variant?: 'inline' | 'sheet';
    panel: BoardPanel;
    onClose: () => void;
    issues: BoardIssueDto[];
    columns: BoardColumnDto[];
    cardLayout: BoardCardLayout;
    onCardFieldChange: (field: CardField, visible: boolean) => void;
    onResetView: () => void;
    onSelectIssue: (issue: BoardIssueDto) => void;
}) {
    const { t } = useTranslation();

    return (
        <aside
            className={
                variant === 'sheet'
                    ? 'flex min-h-0 flex-1 flex-col'
                    : 'flex w-80 shrink-0 flex-col border-l border-[var(--border-default)] bg-[var(--bg-canvas)] pl-5'
            }
            data-testid={`board-panel-${panel}`}
        >
            <div className={`flex items-center justify-between pb-3 ${variant === 'sheet' ? 'min-h-8 pr-8' : ''}`}>
                <h2 className="text-base font-semibold text-[var(--text-primary)]" aria-hidden={variant === 'sheet'}>
                    {panel === 'insights' ? t('m2.board.insights') : t('m2.board.viewSettings')}
                </h2>
                {/* The sheet renders its own close button. */}
                {variant === 'inline' && (
                    <button
                        type="button"
                        onClick={onClose}
                        aria-label={t('common.close')}
                        className="flex h-8 w-8 items-center justify-center rounded-md text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
                    >
                        <X className="h-4 w-4" />
                    </button>
                )}
            </div>
            {panel === 'insights' ? (
                <InsightsContent issues={issues} columns={columns} onSelectIssue={onSelectIssue} />
            ) : (
                <ViewSettingsContent
                    cardLayout={cardLayout}
                    onCardFieldChange={onCardFieldChange}
                    onReset={onResetView}
                />
            )}
        </aside>
    );
}

type InsightTab = 'all' | 'due' | 'stuck' | 'blocked';

const TAB_LABELS: Record<InsightTab, TranslationKey> = {
    all: 'm2.board.insightsAll',
    due: 'm2.board.insightsDue',
    stuck: 'm2.board.insightsStuck',
    blocked: 'm2.board.insightsBlocked',
};

function InsightsContent({
    issues,
    columns,
    onSelectIssue,
}: {
    issues: BoardIssueDto[];
    columns: BoardColumnDto[];
    onSelectIssue: (issue: BoardIssueDto) => void;
}) {
    const { t, locale } = useTranslation();
    const [tab, setTab] = useState<InsightTab>('all');

    const buckets = useMemo(() => {
        const open = issues.filter((i) => i.status.category !== 'done');
        const due = open.filter((i) => i.due_date && daysUntil(i.due_date) <= DUE_WINDOW_DAYS);
        const stuck = open.filter((i) => daysSince(i.updated_at) >= STUCK_DAYS);
        const blocked = open.filter((i) => i.is_blocked);
        const all = open.filter((i) => due.includes(i) || stuck.includes(i) || blocked.includes(i));
        return { all, due, stuck, blocked };
    }, [issues]);

    const summary: Record<InsightTab, string> = {
        all: t('m2.board.insightsAllSummary', { count: buckets.all.length }),
        due: t('m2.board.insightsDueSummary', { count: buckets.due.length }),
        stuck: t('m2.board.insightsStuckSummary', { count: buckets.stuck.length, days: STUCK_DAYS }),
        blocked: t('m2.board.insightsBlockedSummary', { count: buckets.blocked.length }),
    };

    const columnStats = useMemo(
        () =>
            columns.map((col) => {
                const colIssues = issues.filter((i) => col.status_ids.includes(i.status_id));
                return {
                    column: col,
                    count: colIssues.length,
                    points: colIssues.reduce((sum, i) => sum + (i.story_points ?? 0), 0),
                };
            }),
        [columns, issues],
    );
    const maxCount = Math.max(1, ...columnStats.map((s) => s.count));
    const list = buckets[tab];

    return (
        <div className="min-h-0 flex-1 space-y-6 overflow-y-auto pr-1 pb-6">
            <p className="text-sm text-[var(--text-secondary)]">{t('m2.board.insightsDesc')}</p>

            <section className="space-y-3">
                <h3 className="text-sm font-semibold text-[var(--text-primary)]">{t('m2.board.insightsAttention')}</h3>
                <div className="flex gap-3 border-b border-[var(--border-default)]" role="tablist">
                    {(Object.keys(TAB_LABELS) as InsightTab[]).map((key) => (
                        <button
                            key={key}
                            type="button"
                            role="tab"
                            aria-selected={tab === key}
                            onClick={() => setTab(key)}
                            className={`-mb-px border-b-2 pb-1.5 text-sm font-medium transition-colors cursor-pointer ${
                                tab === key
                                    ? 'border-[var(--accent-primary)] text-[var(--accent-fg)]'
                                    : 'border-transparent text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                            }`}
                        >
                            {t(TAB_LABELS[key])}
                            <span className="ml-1 text-xs opacity-70">{buckets[key].length}</span>
                        </button>
                    ))}
                </div>
                <p className="text-xs text-[var(--text-muted)]">
                    {list.length === 0 ? t('m2.board.insightsNone') : summary[tab]}
                </p>
                <ul className="space-y-2">
                    {list.map((iss) => {
                        const overdue = iss.due_date !== null && daysUntil(iss.due_date) < 0;
                        return (
                            <li key={iss.id}>
                                <button
                                    type="button"
                                    onClick={() => onSelectIssue(iss)}
                                    className="flex w-full gap-2 rounded-md border border-[var(--border-default)] p-2.5 text-left hover:bg-[var(--bg-surface)] cursor-pointer"
                                >
                                    <IssueTypeIcon
                                        slug={iss.issue_type.slug}
                                        icon={iss.issue_type.icon}
                                        color={iss.issue_type.color}
                                        size={16}
                                    />
                                    <span className="min-w-0 flex-1 space-y-1">
                                        <span className="block text-[11px] font-semibold uppercase text-[var(--text-muted)]">
                                            {iss.key} · {iss.status.name}
                                        </span>
                                        <span className="block truncate text-sm text-[var(--text-primary)]">
                                            {iss.summary}
                                        </span>
                                        <span className="flex flex-wrap gap-1.5">
                                            {iss.due_date && (tab === 'all' || tab === 'due') && (
                                                <Chip tone={overdue ? 'danger' : 'default'}>
                                                    <CalendarDays className="h-3 w-3" />
                                                    {overdue
                                                        ? t('m2.board.overdue')
                                                        : t('m2.board.dueOn', {
                                                              date: formatShortDate(iss.due_date, locale),
                                                          })}
                                                </Chip>
                                            )}
                                            {iss.is_blocked && (tab === 'all' || tab === 'blocked') && (
                                                <Chip tone="danger">
                                                    <AlertTriangle className="h-3 w-3" />
                                                    {t('m2.board.blocked')}
                                                </Chip>
                                            )}
                                            {(tab === 'all' || tab === 'stuck') &&
                                                daysSince(iss.updated_at) >= STUCK_DAYS && (
                                                    <Chip tone="warning">
                                                        <Clock className="h-3 w-3" />
                                                        {daysSince(iss.updated_at)}d
                                                    </Chip>
                                                )}
                                        </span>
                                    </span>
                                </button>
                            </li>
                        );
                    })}
                </ul>
            </section>

            <section className="space-y-3">
                <h3 className="text-sm font-semibold text-[var(--text-primary)]">{t('m2.board.insightsProgress')}</h3>
                <ul className="space-y-2.5">
                    {columnStats.map(({ column, count, points }) => (
                        <li key={column.id} className="space-y-1">
                            <div className="flex items-center justify-between text-xs">
                                <span className="truncate font-medium text-[var(--text-secondary)]">{column.name}</span>
                                <span className="shrink-0 text-[var(--text-muted)]">
                                    {count}
                                    {points > 0 && <> · {t('m2.board.insightsPoints', { points })}</>}
                                </span>
                            </div>
                            <div className="h-1.5 overflow-hidden rounded-full bg-[var(--bg-subtle)]">
                                <div
                                    className="h-full rounded-full bg-[var(--accent-primary)]"
                                    style={{ width: `${(count / maxCount) * 100}%` }}
                                />
                            </div>
                        </li>
                    ))}
                </ul>
            </section>
        </div>
    );
}

function Chip({ tone, children }: { tone: 'default' | 'danger' | 'warning'; children: React.ReactNode }) {
    const toneClass =
        tone === 'danger'
            ? 'border-[var(--danger-fg)]/40 bg-[var(--danger-bg)] text-[var(--danger-fg)]'
            : tone === 'warning'
              ? 'border-[var(--warning-fg)]/30 bg-[var(--warning-bg)] text-[var(--warning-fg)]'
              : 'border-[var(--border-default)] text-[var(--text-secondary)]';
    return (
        <span
            className={`inline-flex items-center gap-1 rounded-sm border px-1.5 py-px text-[11px] font-medium ${toneClass}`}
        >
            {children}
        </span>
    );
}

function ViewSettingsContent({
    cardLayout,
    onCardFieldChange,
    onReset,
}: {
    cardLayout: BoardCardLayout;
    onCardFieldChange: (field: CardField, visible: boolean) => void;
    onReset: () => void;
}) {
    const { t } = useTranslation();
    const { isCompact, setDensity } = useDensity();

    return (
        <div className="min-h-0 flex-1 space-y-6 overflow-y-auto pr-1 pb-6">
            <section className="space-y-1">
                <h3 className="pb-1 text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                    {t('m2.board.viewSettingsFields')}
                </h3>
                {CARD_FIELDS.map((field) => (
                    <label
                        key={field}
                        className="flex cursor-pointer items-center justify-between rounded-md px-2 py-2 text-sm text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
                    >
                        {t(FIELD_LABELS[field])}
                        <Switch
                            checked={cardLayout[field] !== false}
                            onCheckedChange={(checked) => onCardFieldChange(field, checked)}
                            data-testid={`view-field-${field}`}
                        />
                    </label>
                ))}
            </section>
            <section className="space-y-1">
                <h3 className="pb-1 text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                    {t('m2.board.viewSettingsLayout')}
                </h3>
                <label className="flex cursor-pointer items-center justify-between rounded-md px-2 py-2 text-sm text-[var(--text-primary)] hover:bg-[var(--bg-hover)]">
                    {t('m2.board.compactCards')}
                    <Switch
                        checked={isCompact}
                        onCheckedChange={(checked) => setDensity(checked ? 'compact' : 'comfortable')}
                    />
                </label>
            </section>
            <button
                type="button"
                onClick={onReset}
                className="w-full rounded-md border border-[var(--border-default)] px-3 py-1.5 text-sm font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] cursor-pointer"
            >
                {t('m2.board.resetView')}
            </button>
        </div>
    );
}
