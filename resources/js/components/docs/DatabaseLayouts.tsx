import { ChevronLeft, ChevronRight, Plus } from 'lucide-react';
import { type ReactNode, useState } from 'react';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';
import { titleColumn } from '@/lib/databaseColumns';
import { coverImage, dayNumber, dayString, monthWeeks, timelineSpans } from '@/lib/databaseViews';
import { ROW_DRAG_TYPE } from '@/components/docs/DatabaseTable';
import type { DatabaseColumnDef, PageDatabaseRowDto } from './InlineDatabaseView';

interface LayoutProps {
    rows: PageDatabaseRowDto[];
    /** The row's name, linked to its page when it has one. */
    title: (row: PageDatabaseRowDto) => ReactNode;
}

function NoDateColumn() {
    const { t } = useTranslation();
    return <p className="p-4 text-xs text-[var(--text-muted)]">{t('docs.database.needsDateColumn')}</p>;
}

export function DatabaseCalendar({
    rows,
    title,
    dateColumn,
    onAdd,
}: LayoutProps & { dateColumn: DatabaseColumnDef | null; onAdd?: (date: string) => void }) {
    const { t, locale } = useTranslation();
    const [month, setMonth] = useState(() => {
        const now = new Date();
        return { year: now.getFullYear(), month: now.getMonth() };
    });
    if (!dateColumn) return <NoDateColumn />;

    const weeks = monthWeeks(month.year, month.month);
    const byDay = new Map<number, PageDatabaseRowDto[]>();
    let undated = 0;
    for (const row of rows) {
        const day = dayNumber(row.cells?.[dateColumn.id]);
        if (day === null) undated += 1;
        else byDay.set(day, [...(byDay.get(day) ?? []), row]);
    }
    const move = (by: number) => {
        const next = new Date(month.year, month.month + by, 1);
        setMonth({ year: next.getFullYear(), month: next.getMonth() });
    };
    const format = (day: number, options: Intl.DateTimeFormatOptions) =>
        new Intl.DateTimeFormat(locale, { ...options, timeZone: 'UTC' }).format(day * 86_400_000);

    return (
        <div className="p-2" data-testid="inline-database-calendar">
            <div className="mb-1 flex items-center gap-1">
                <Button
                    type="button"
                    variant="ghost"
                    size="icon"
                    className="size-6"
                    onClick={() => move(-1)}
                    aria-label={t('docs.database.previousMonth')}
                >
                    <ChevronLeft className="size-3.5" />
                </Button>
                <span className="min-w-32 text-center text-xs font-semibold capitalize">
                    {format(Date.UTC(month.year, month.month, 1) / 86_400_000, { month: 'long', year: 'numeric' })}
                </span>
                <Button
                    type="button"
                    variant="ghost"
                    size="icon"
                    className="size-6"
                    onClick={() => move(1)}
                    aria-label={t('docs.database.nextMonth')}
                >
                    <ChevronRight className="size-3.5" />
                </Button>
                {undated > 0 && (
                    <span className="ml-auto text-[11px] text-[var(--text-muted)]">
                        {t('docs.database.undated', { count: undated })}
                    </span>
                )}
            </div>
            <div className="overflow-x-auto">
                <div className="grid min-w-[560px] grid-cols-7 border-t border-l border-[var(--border-subtle)]">
                    {weeks[0].map((day) => (
                        <div
                            key={day}
                            className="border-r border-b border-[var(--border-subtle)] px-1.5 py-1 text-[11px] font-semibold text-[var(--text-muted)]"
                        >
                            {format(day, { weekday: 'short' })}
                        </div>
                    ))}
                    {weeks.flat().map((day) => {
                        const inMonth = new Date(day * 86_400_000).getUTCMonth() === month.month;
                        return (
                            <div
                                key={day}
                                className={`group/day min-h-20 min-w-0 space-y-1 border-r border-b border-[var(--border-subtle)] p-1 ${inMonth ? '' : 'bg-[var(--bg-subtle)]/50'}`}
                            >
                                <div className="flex items-center justify-between text-[11px] text-[var(--text-muted)]">
                                    <span>{new Date(day * 86_400_000).getUTCDate()}</span>
                                    {onAdd && (
                                        <button
                                            type="button"
                                            className="cursor-pointer opacity-0 group-hover/day:opacity-100 focus-visible:opacity-100"
                                            onClick={() => onAdd(dayString(day))}
                                            aria-label={t('docs.database.addOnDate', { date: dayString(day) })}
                                        >
                                            <Plus className="size-3" />
                                        </button>
                                    )}
                                </div>
                                {byDay.get(day)?.map((row) => (
                                    <div
                                        key={row.id}
                                        className="truncate rounded bg-[var(--accent-subtle)] px-1 py-0.5 text-[11px]"
                                    >
                                        {title(row)}
                                    </div>
                                ))}
                            </div>
                        );
                    })}
                </div>
            </div>
        </div>
    );
}

export function DatabaseTimeline({
    rows,
    title,
    startColumn,
    endColumn,
}: LayoutProps & { startColumn: DatabaseColumnDef | null; endColumn: DatabaseColumnDef | null }) {
    const { t } = useTranslation();
    if (!startColumn) return <NoDateColumn />;

    const { spans, from, to } = timelineSpans(
        rows,
        (row) => row.cells?.[startColumn.id],
        (row) => (endColumn ? row.cells?.[endColumn.id] : null),
    );
    const undated = rows.length - spans.length;

    return (
        <div className="overflow-x-auto p-3" data-testid="inline-database-timeline">
            <div className="min-w-[560px] space-y-1">
                {spans.length > 0 && (
                    <div className="flex justify-between pl-40 text-[11px] text-[var(--text-muted)]">
                        <span>{dayString(from)}</span>
                        <span>{dayString(to)}</span>
                    </div>
                )}
                {spans.map((span) => (
                    <div key={span.item.id} className="flex items-center text-xs">
                        <div className="w-40 shrink-0 truncate pr-2">{title(span.item)}</div>
                        <div className="relative h-5 flex-1 rounded bg-[var(--bg-subtle)]">
                            <div
                                className="absolute top-0.5 bottom-0.5 min-w-1.5 rounded bg-[var(--accent-fg)]"
                                style={{ left: `${span.left}%`, width: `${span.width}%` }}
                                title={`${dayString(span.start)} – ${dayString(span.end)}`}
                            />
                        </div>
                    </div>
                ))}
            </div>
            {undated > 0 && (
                <p className="mt-2 text-[11px] text-[var(--text-muted)]">
                    {t('docs.database.undated', { count: undated })}
                </p>
            )}
        </div>
    );
}

export function DatabaseGallery({
    rows,
    title,
    columns,
    cellLabel,
    actions,
}: LayoutProps & {
    columns: DatabaseColumnDef[];
    cellLabel: (column: DatabaseColumnDef, value: unknown) => string;
    actions: (row: PageDatabaseRowDto) => ReactNode;
}) {
    const { t } = useTranslation();
    const nameColumn = titleColumn(columns);

    return (
        <div className="grid grid-cols-1 gap-3 p-3 sm:grid-cols-2 lg:grid-cols-3" data-testid="inline-database-gallery">
            {rows.length === 0 && <p className="text-xs text-[var(--text-muted)]">{t('docs.database.emptyRows')}</p>}
            {rows.map((row) => {
                const cover = coverImage(columns.map((c) => row.cells?.[c.id]));
                return (
                    <div
                        key={row.id}
                        className="overflow-hidden rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] text-xs"
                    >
                        {cover ? (
                            <img src={cover} alt="" loading="lazy" className="h-28 w-full object-cover" />
                        ) : (
                            <div className="h-2 bg-[var(--bg-subtle)]" />
                        )}
                        <div className="space-y-1 p-2.5">
                            <div className="flex items-start justify-between gap-1 font-medium">
                                <span className="pt-1">{title(row)}</span>
                                <span className="shrink-0">{actions(row)}</span>
                            </div>
                            <RowDetails
                                row={row}
                                columns={columns.filter((c) => c.id !== nameColumn?.id)}
                                cellLabel={cellLabel}
                                skip={cover}
                            />
                        </div>
                    </div>
                );
            })}
        </div>
    );
}

export function DatabaseBoard({
    rows,
    title,
    columns,
    groupColumn,
    cellLabel,
    actions,
    onMove,
    onAdd,
}: LayoutProps & {
    columns: DatabaseColumnDef[];
    groupColumn: DatabaseColumnDef | null;
    cellLabel: (column: DatabaseColumnDef, value: unknown) => string;
    actions: (row: PageDatabaseRowDto) => ReactNode;
    onMove?: (rowId: number, value: string | null) => void;
    onAdd?: (value: string) => void;
}) {
    const { t } = useTranslation();
    const [dragged, setDragged] = useState<number | null>(null);
    const [over, setOver] = useState<string | null>(null);
    if (!groupColumn) {
        return <p className="p-4 text-xs text-[var(--text-muted)]">{t('docs.database.needsStatusColumn')}</p>;
    }

    const groups = new Map<string, PageDatabaseRowDto[]>((groupColumn.options ?? []).map((option) => [option, []]));
    for (const row of rows) {
        const value = row.cells?.[groupColumn.id];
        const key = typeof value === 'string' ? value : '';
        groups.set(key, [...(groups.get(key) ?? []), row]);
    }
    const nameColumn = titleColumn(columns);
    const details = columns.filter((c) => c.id !== nameColumn?.id && c.id !== groupColumn.id);

    return (
        <div className="flex gap-3 overflow-x-auto p-3" data-testid="inline-database-board">
            {[...groups].map(([value, groupRows]) => (
                <div
                    key={value}
                    className={`w-64 shrink-0 rounded-md p-2 ${over === value ? 'bg-[var(--accent-subtle)]' : 'bg-[var(--bg-subtle)]'}`}
                    onDragOver={(e) => {
                        if (dragged === null) return;
                        e.preventDefault();
                        setOver(value);
                    }}
                    onDragLeave={(e) => {
                        if (!e.currentTarget.contains(e.relatedTarget as Node | null)) setOver(null);
                    }}
                    onDrop={(e) => {
                        e.preventDefault();
                        if (dragged !== null && !groupRows.some((row) => row.id === dragged)) {
                            onMove?.(dragged, value || null);
                        }
                        setDragged(null);
                        setOver(null);
                    }}
                >
                    <div className="mb-2 flex items-center gap-2 px-1 text-xs font-semibold">
                        <span className="truncate">{value || t('docs.database.ungrouped')}</span>
                        <span className="font-normal text-[var(--text-muted)]">{groupRows.length}</span>
                    </div>
                    <div className="space-y-2">
                        {groupRows.map((row) => (
                            <div
                                key={row.id}
                                draggable={Boolean(onMove)}
                                onDragStart={(e) => {
                                    e.stopPropagation();
                                    e.dataTransfer.effectAllowed = 'move';
                                    // Firefox starts no drag without data.
                                    e.dataTransfer.setData(ROW_DRAG_TYPE, String(row.id));
                                    setDragged(row.id);
                                }}
                                onDragEnd={() => {
                                    setDragged(null);
                                    setOver(null);
                                }}
                                className={`space-y-1 rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] p-2.5 text-xs hover:border-[var(--border-strong)] ${onMove ? 'cursor-grab' : ''} ${dragged === row.id ? 'opacity-50' : ''}`}
                            >
                                <div className="flex items-start justify-between gap-1 font-medium">
                                    <span className="line-clamp-2 pt-1">{title(row)}</span>
                                    <span className="shrink-0">{actions(row)}</span>
                                </div>
                                <RowDetails row={row} columns={details} cellLabel={cellLabel} />
                                {/* Moves a card without dragging, for keyboards and touch screens. */}
                                {onMove && (
                                    <select
                                        value={value}
                                        aria-label={groupColumn.name}
                                        onChange={(e) => onMove(row.id, e.target.value || null)}
                                        className="h-7 w-full cursor-pointer rounded border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-1.5 text-[11px] text-[var(--text-secondary)]"
                                    >
                                        <option value="">{t('docs.database.ungrouped')}</option>
                                        {[...groups.keys()].filter(Boolean).map((option) => (
                                            <option key={option} value={option}>
                                                {option}
                                            </option>
                                        ))}
                                    </select>
                                )}
                            </div>
                        ))}
                        {onAdd && (
                            <button
                                type="button"
                                onClick={() => onAdd(value)}
                                className="flex w-full cursor-pointer items-center gap-1.5 rounded px-2 py-1.5 text-xs text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                            >
                                <Plus className="h-3.5 w-3.5" />
                                {t('docs.database.addRow')}
                            </button>
                        )}
                    </div>
                </div>
            ))}
        </div>
    );
}

function RowDetails({
    row,
    columns,
    cellLabel,
    skip,
}: {
    row: PageDatabaseRowDto;
    columns: DatabaseColumnDef[];
    cellLabel: (column: DatabaseColumnDef, value: unknown) => string;
    skip?: string | null;
}) {
    return columns.map((column) => {
        const label = cellLabel(column, row.cells?.[column.id]);
        if (!label || label === skip) return null;
        return (
            <div key={column.id} className="truncate text-[11px] text-[var(--text-muted)]">
                {column.name}: <span className="text-[var(--text-primary)]">{label}</span>
            </div>
        );
    });
}
