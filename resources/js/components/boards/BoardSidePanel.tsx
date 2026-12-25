import type { EChartsOption } from 'echarts';
import { AlertTriangle, CalendarDays, Clock, Flag, X } from 'lucide-react';
import { useMemo, useState } from 'react';
import { EChart } from '@/components/charts/EChart';
import { IssueTypeIcon } from '@/components/icons/JiraIcons';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { useDensity } from '@/hooks/useDensity';
import { type TranslationKey, useTranslation } from '@/i18n';
import type {
    BoardColumnAxis,
    BoardColumnDto,
    BoardIssueDto,
    ExtendedBoardCardLayout,
    StatusTimeStatDto,
} from '@/types/board';
import {
    type BoardScrollMode,
    CARD_FIELDS,
    type CardField,
    type ColumnWidthMode,
    daysSince,
    daysUntil,
    formatShortDate,
} from './boardView';

export type BoardPanel = 'insights' | 'view';

const STUCK_DAYS = 7;
const DUE_WINDOW_DAYS = 7;

const FIELD_LABELS: Record<CardField, TranslationKey> = {
    show_key: 'agile.board.fieldKey',
    show_assignee: 'agile.board.fieldAssignee',
    show_priority: 'agile.board.fieldPriority',
    show_story_points: 'agile.board.fieldStoryPoints',
    show_labels: 'agile.board.fieldLabels',
    show_epic: 'agile.board.fieldEpic',
    show_due_date: 'agile.board.fieldDueDate',
    show_flagged: 'agile.board.fieldFlagged',
    show_development: 'agile.board.fieldDevelopment',
    show_versions: 'issues.fixVersions',
};

function formatDuration(seconds: number): string {
    if (seconds < 60) return `${Math.max(1, seconds)}s`;
    if (seconds < 3600) return `${Math.round(seconds / 60)}m`;
    if (seconds < 86400) return `${(seconds / 3600).toFixed(1).replace(/\.0$/, '')}h`;
    const days = Math.floor(seconds / 86400);
    const hours = Math.round((seconds % 86400) / 3600);
    return hours > 0 ? `${days}d ${hours}h` : `${days}d`;
}

function statusCategoryColor(category: StatusTimeStatDto['status_category']): string {
    switch (category) {
        case 'done':
            return '#22a06b';
        case 'in_progress':
            return '#0c66e4';
        default:
            return '#626f86';
    }
}

export function BoardSidePanel({
    variant = 'inline',
    panel,
    onClose,
    issues,
    columns,
    statusTimeStats = [],
    cardLayout,
    onCardFieldChange,
    hideDoneDays,
    onHideDoneDaysChange,
    columnMode,
    onColumnModeChange,
    scrollMode,
    onScrollModeChange,
    compactCards,
    onCompactCardsChange,
    columnAxis,
    onColumnAxisChange,
    onResetView,
    onSelectIssue,
}: {
    variant?: 'inline' | 'sheet';
    panel: BoardPanel;
    onClose: () => void;
    issues: BoardIssueDto[];
    columns: BoardColumnDto[];
    statusTimeStats?: StatusTimeStatDto[];
    cardLayout: ExtendedBoardCardLayout;
    onCardFieldChange: (field: CardField, visible: boolean) => void;
    hideDoneDays: number | null;
    onHideDoneDaysChange: (days: number | null) => void;
    columnMode: ColumnWidthMode;
    onColumnModeChange: (mode: ColumnWidthMode) => void;
    scrollMode: BoardScrollMode;
    onScrollModeChange: (mode: BoardScrollMode) => void;
    compactCards?: boolean;
    onCompactCardsChange?: (compact: boolean) => void;
    columnAxis: BoardColumnAxis;
    onColumnAxisChange: (axis: BoardColumnAxis) => void;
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
                    {panel === 'insights' ? t('agile.board.insights') : t('agile.board.viewSettings')}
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
                <InsightsContent
                    issues={issues}
                    columns={columns}
                    statusTimeStats={statusTimeStats}
                    onSelectIssue={onSelectIssue}
                />
            ) : (
                <ViewSettingsContent
                    cardLayout={cardLayout}
                    onCardFieldChange={onCardFieldChange}
                    hideDoneDays={hideDoneDays}
                    onHideDoneDaysChange={onHideDoneDaysChange}
                    columnMode={columnMode}
                    onColumnModeChange={onColumnModeChange}
                    scrollMode={scrollMode}
                    onScrollModeChange={onScrollModeChange}
                    compactCards={compactCards}
                    onCompactCardsChange={onCompactCardsChange}
                    columnAxis={columnAxis}
                    onColumnAxisChange={onColumnAxisChange}
                    onReset={onResetView}
                />
            )}
        </aside>
    );
}

type InsightTab = 'all' | 'due' | 'stuck' | 'blocked' | 'flagged';

const TAB_LABELS: Record<InsightTab, TranslationKey> = {
    all: 'agile.board.insightsAll',
    due: 'agile.board.insightsDue',
    stuck: 'agile.board.insightsStuck',
    blocked: 'agile.board.insightsBlocked',
    flagged: 'agile.board.insightsFlagged',
};

function InsightsContent({
    issues,
    columns,
    statusTimeStats,
    onSelectIssue,
}: {
    issues: BoardIssueDto[];
    columns: BoardColumnDto[];
    statusTimeStats: StatusTimeStatDto[];
    onSelectIssue: (issue: BoardIssueDto) => void;
}) {
    const { t, locale } = useTranslation();
    const [tab, setTab] = useState<InsightTab>('all');

    const buckets = useMemo(() => {
        const open = issues.filter((i) => i.status.category !== 'done');
        const due = open.filter((i) => i.due_date && daysUntil(i.due_date) <= DUE_WINDOW_DAYS);
        const stuck = open.filter((i) => daysSince(i.updated_at) >= STUCK_DAYS);
        const blocked = open.filter((i) => i.is_blocked);
        const flagged = open.filter((i) => i.is_flagged);
        const all = open.filter(
            (i) => due.includes(i) || stuck.includes(i) || blocked.includes(i) || flagged.includes(i),
        );
        return { all, due, stuck, blocked, flagged };
    }, [issues]);

    const summary: Record<InsightTab, string> = {
        all: t('agile.board.insightsAllSummary', { count: buckets.all.length }),
        due: t('agile.board.insightsDueSummary', { count: buckets.due.length }),
        stuck: t('agile.board.insightsStuckSummary', { count: buckets.stuck.length, days: STUCK_DAYS }),
        blocked: t('agile.board.insightsBlockedSummary', { count: buckets.blocked.length }),
        flagged: t('agile.board.insightsFlaggedSummary', { count: buckets.flagged.length }),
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

    const timeChartOption = useMemo<EChartsOption>(
        () => ({
            tooltip: {
                trigger: 'axis',
                axisPointer: { type: 'shadow' },
                formatter: (params: unknown) => {
                    const arr = Array.isArray(params) ? params : [params];
                    const item = arr[0] as { dataIndex?: number } | undefined;
                    const stat = item?.dataIndex !== undefined ? statusTimeStats[item.dataIndex] : undefined;
                    if (!stat) return '';
                    return `${stat.status_name}<br/>${t('agile.board.insightsAvgTime', {
                        time: formatDuration(stat.avg_seconds),
                    })} · ${t('agile.board.insightsTotalTime', {
                        time: formatDuration(stat.total_seconds),
                    })}`;
                },
            },
            grid: { left: 8, right: 16, top: 8, bottom: 20, containLabel: true },
            xAxis: {
                type: 'value',
                axisLabel: { fontSize: 10, formatter: (v: number) => `${v}h` },
                splitLine: { lineStyle: { opacity: 0.25 } },
            },
            yAxis: {
                type: 'category',
                inverse: true,
                data: statusTimeStats.map((s) => s.status_name),
                axisLabel: { fontSize: 11, width: 88, overflow: 'truncate' },
            },
            series: [
                {
                    type: 'bar',
                    barMaxWidth: 16,
                    data: statusTimeStats.map((s) => ({
                        value: Number((s.avg_seconds / 3600).toFixed(2)),
                        itemStyle: {
                            color: statusCategoryColor(s.status_category),
                            borderRadius: [0, 3, 3, 0],
                        },
                    })),
                },
            ],
        }),
        [statusTimeStats, t],
    );

    return (
        <div className="min-h-0 flex-1 space-y-6 overflow-y-auto pr-1 pb-6">
            <p className="text-sm text-[var(--text-secondary)]">{t('agile.board.insightsDesc')}</p>

            <section className="space-y-3">
                <h3 className="text-sm font-semibold text-[var(--text-primary)]">
                    {t('agile.board.insightsAttention')}
                </h3>
                <div className="flex flex-wrap gap-2.5 border-b border-[var(--border-default)]" role="tablist">
                    {(Object.keys(TAB_LABELS) as InsightTab[]).map((key) => (
                        <button
                            key={key}
                            type="button"
                            role="tab"
                            aria-selected={tab === key}
                            data-testid={`insights-tab-${key}`}
                            onClick={() => setTab(key)}
                            className={`-mb-px border-b-2 pb-1.5 text-xs font-medium transition-colors cursor-pointer ${
                                tab === key
                                    ? 'border-[var(--accent-primary)] text-[var(--accent-fg)]'
                                    : 'border-transparent text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                            }`}
                        >
                            {t(TAB_LABELS[key])}
                            <span className="ml-1 text-[11px] opacity-70">{buckets[key].length}</span>
                        </button>
                    ))}
                </div>
                <p className="text-xs text-[var(--text-muted)]">
                    {list.length === 0 ? t('agile.board.insightsNone') : summary[tab]}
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
                                                        ? t('agile.board.overdue')
                                                        : t('agile.board.dueOn', {
                                                              date: formatShortDate(iss.due_date, locale),
                                                          })}
                                                </Chip>
                                            )}
                                            {iss.is_flagged && (tab === 'all' || tab === 'flagged') && (
                                                <Chip tone="warning">
                                                    <Flag className="h-3 w-3 fill-current" />
                                                    {t('agile.board.flagged')}
                                                </Chip>
                                            )}
                                            {iss.is_blocked && (tab === 'all' || tab === 'blocked') && (
                                                <Chip tone="danger">
                                                    <AlertTriangle className="h-3 w-3" />
                                                    {t('agile.board.blocked')}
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
                <h3 className="text-sm font-semibold text-[var(--text-primary)]">
                    {t('agile.board.insightsProgress')}
                </h3>
                <ul className="space-y-2.5">
                    {columnStats.map(({ column, count, points }) => (
                        <li key={column.id} className="space-y-1">
                            <div className="flex items-center justify-between text-xs">
                                <span className="truncate font-medium text-[var(--text-secondary)]">{column.name}</span>
                                <span className="shrink-0 text-[var(--text-muted)]">
                                    {count}
                                    {points > 0 && <> · {t('agile.board.insightsPoints', { points })}</>}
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

            <section className="space-y-3" data-testid="insights-time-in-status">
                <h3 className="text-sm font-semibold text-[var(--text-primary)]">
                    {t('agile.board.insightsTimeInStatus')}
                </h3>
                {statusTimeStats.length === 0 ? (
                    <p className="text-xs text-[var(--text-muted)]">{t('agile.board.insightsTimeInStatusEmpty')}</p>
                ) : (
                    <>
                        <EChart
                            option={timeChartOption}
                            height={Math.max(140, statusTimeStats.length * 36 + 32)}
                            testId="insights-time-in-status-chart"
                        />
                        <ul className="space-y-1.5">
                            {statusTimeStats.map((stat) => (
                                <li
                                    key={stat.status_id}
                                    className="flex items-center justify-between gap-2 text-xs text-[var(--text-secondary)]"
                                >
                                    <span className="truncate font-medium">{stat.status_name}</span>
                                    <span className="shrink-0 text-[var(--text-muted)]">
                                        {t('agile.board.insightsAvgTime', { time: formatDuration(stat.avg_seconds) })} ·{' '}
                                        {t('agile.board.insightsTotalTime', {
                                            time: formatDuration(stat.total_seconds),
                                        })}
                                    </span>
                                </li>
                            ))}
                        </ul>
                    </>
                )}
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

const COLUMN_AXIS_LABELS: Record<BoardColumnAxis, TranslationKey> = {
    status: 'planning.axisStatus',
    assignee: 'planning.axisAssignee',
    priority: 'planning.axisPriority',
    fix_version: 'planning.axisFixVersion',
    parent: 'planning.axisParent',
};

const HIDE_DONE_OPTIONS = [1, 3, 7, 14, 30];

function ViewSettingsContent({
    cardLayout,
    onCardFieldChange,
    hideDoneDays,
    onHideDoneDaysChange,
    columnMode,
    onColumnModeChange,
    scrollMode,
    onScrollModeChange,
    compactCards,
    onCompactCardsChange,
    columnAxis,
    onColumnAxisChange,
    onReset,
}: {
    cardLayout: ExtendedBoardCardLayout;
    onCardFieldChange: (field: CardField, visible: boolean) => void;
    hideDoneDays: number | null;
    onHideDoneDaysChange: (days: number | null) => void;
    columnMode: ColumnWidthMode;
    onColumnModeChange: (mode: ColumnWidthMode) => void;
    scrollMode: BoardScrollMode;
    onScrollModeChange: (mode: BoardScrollMode) => void;
    compactCards?: boolean;
    onCompactCardsChange?: (compact: boolean) => void;
    columnAxis: BoardColumnAxis;
    onColumnAxisChange: (axis: BoardColumnAxis) => void;
    onReset: () => void;
}) {
    const { t } = useTranslation();
    const { isCompact, setDensity } = useDensity();
    const compactEnabled = onCompactCardsChange ? Boolean(compactCards) : isCompact;

    return (
        <div className="min-h-0 flex-1 space-y-6 overflow-y-auto pr-1 pb-6">
            <section className="space-y-1.5">
                <h3 className="pb-1 text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                    {t('planning.columnAxis')}
                </h3>
                <Select value={columnAxis} onValueChange={(axis) => onColumnAxisChange(axis as BoardColumnAxis)}>
                    <SelectTrigger className="h-8 text-xs" aria-label={t('planning.columnAxis')}>
                        <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                        {(Object.keys(COLUMN_AXIS_LABELS) as BoardColumnAxis[]).map((axis) => (
                            <SelectItem key={axis} value={axis}>
                                {t(COLUMN_AXIS_LABELS[axis])}
                            </SelectItem>
                        ))}
                    </SelectContent>
                </Select>
            </section>
            <section className="space-y-1">
                <h3 className="pb-1 text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                    {t('agile.board.viewSettingsFields')}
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
            <section className="space-y-3">
                <h3 className="pb-1 text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                    {t('agile.board.viewSettingsLayout')}
                </h3>
                <label className="flex cursor-pointer items-center justify-between rounded-md px-2 py-2 text-sm text-[var(--text-primary)] hover:bg-[var(--bg-hover)]">
                    {t('agile.board.compactCards')}
                    <Switch
                        checked={compactEnabled}
                        onCheckedChange={(checked) =>
                            onCompactCardsChange
                                ? onCompactCardsChange(checked)
                                : setDensity(checked ? 'compact' : 'comfortable')
                        }
                    />
                </label>

                <div className="space-y-2 rounded-md px-2 py-1.5" data-testid="view-hide-done-days">
                    <div className="flex items-center justify-between text-sm text-[var(--text-primary)]">
                        <span>{t('agile.board.hideDoneAfter')}</span>
                        <Switch
                            checked={hideDoneDays !== null}
                            onCheckedChange={(checked) => onHideDoneDaysChange(checked ? 7 : null)}
                        />
                    </div>
                    <Select
                        value={hideDoneDays !== null ? String(hideDoneDays) : 'off'}
                        onValueChange={(v) => onHideDoneDaysChange(v === 'off' ? null : Number(v))}
                    >
                        <SelectTrigger className="h-8 text-xs">
                            <SelectValue />
                        </SelectTrigger>
                        <SelectContent>
                            <SelectItem value="off">{t('agile.board.hideDoneOff')}</SelectItem>
                            {HIDE_DONE_OPTIONS.map((d) => (
                                <SelectItem key={d} value={String(d)}>
                                    {t('agile.board.hideDoneDays', { days: d })}
                                </SelectItem>
                            ))}
                        </SelectContent>
                    </Select>
                </div>

                <div className="space-y-1.5 px-2">
                    <span className="block text-sm text-[var(--text-primary)]">{t('agile.board.columnWidthMode')}</span>
                    <div
                        className="grid grid-cols-2 rounded-md border border-[var(--border-default)] bg-[var(--bg-subtle)] p-0.5"
                        data-testid="view-column-mode"
                    >
                        {(['fixed', 'flexible'] as ColumnWidthMode[]).map((mode) => (
                            <button
                                key={mode}
                                type="button"
                                onClick={() => onColumnModeChange(mode)}
                                className={`rounded py-1 text-xs font-medium transition-colors cursor-pointer ${
                                    columnMode === mode
                                        ? 'bg-[var(--bg-canvas)] text-[var(--text-primary)] shadow-xs'
                                        : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                                }`}
                            >
                                {mode === 'fixed'
                                    ? t('agile.board.columnWidthFixed')
                                    : t('agile.board.columnWidthFlexible')}
                            </button>
                        ))}
                    </div>
                </div>

                <div className="space-y-1.5 px-2">
                    <span className="block text-sm text-[var(--text-primary)]">{t('agile.board.scrollMode')}</span>
                    <div
                        className="grid grid-cols-2 rounded-md border border-[var(--border-default)] bg-[var(--bg-subtle)] p-0.5"
                        data-testid="view-scroll-mode"
                    >
                        {(['board', 'column'] as BoardScrollMode[]).map((mode) => (
                            <button
                                key={mode}
                                type="button"
                                onClick={() => onScrollModeChange(mode)}
                                className={`rounded py-1 text-xs font-medium transition-colors cursor-pointer ${
                                    scrollMode === mode
                                        ? 'bg-[var(--bg-canvas)] text-[var(--text-primary)] shadow-xs'
                                        : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                                }`}
                            >
                                {mode === 'board'
                                    ? t('agile.board.scrollModeBoard')
                                    : t('agile.board.scrollModeColumn')}
                            </button>
                        ))}
                    </div>
                </div>
            </section>
            <button
                type="button"
                onClick={onReset}
                className="w-full rounded-md border border-[var(--border-default)] px-3 py-1.5 text-sm font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] cursor-pointer"
            >
                {t('agile.board.resetView')}
            </button>
        </div>
    );
}
