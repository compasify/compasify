import { Link } from '@inertiajs/react';
import { CircleHelp } from 'lucide-react';
import { Tooltip, TooltipTrigger, TooltipContent } from '@/components/ui/tooltip';
import { useState, useRef, useEffect, type KeyboardEvent, type PointerEvent } from 'react';
import type { TableIssueRowDto } from '@/types/views';
import { StatusBadge } from '@/components/icons/JiraIcons';
import { useTranslation } from '@/i18n';
import {
    dateVarianceDays,
    day,
    draggedDateRange,
    formatDependencyLabel,
    iso,
    moveDates,
    type BaselineRow,
    type DateAction,
    type Dependency,
    type JournalSnapshotRow,
    type OutlineTask,
    type TaskDates,
} from '@/lib/views/scheduling';

const scales = { day: 40, week: 16, month: 6, quarter: 2 };
export type Scale = keyof typeof scales;
export const timelineColumns = {
    status: 'views.table.columnsStatus',
    assignee: 'views.table.columnsAssignee',
    start: 'issues.startDate',
    end: 'issues.dueDate',
    startVar: 'planning.startVar',
    finishVar: 'planning.finishVar',
    durationVar: 'planning.durationVar',
} as const;
export type TimelineColumn = keyof typeof timelineColumns;
export type TimelineColorBy = 'epic' | 'status' | 'priority' | 'type';

interface Props {
    items?: Map<number, TableIssueRowDto>;
    todayRequest?: number;
    rows: OutlineTask[];
    today: string;
    scale: Scale;
    columns: TimelineColumn[];
    daysOff: string[];
    showWeekends?: boolean;
    colorBy?: TimelineColorBy;
    links: Dependency[];
    critical: Set<number>;
    baseline: Map<number, BaselineRow | TaskDates>;
    journalSnapshot?: Map<number, JournalSnapshotRow>;
    canExplain: boolean;
    saving: boolean;
    explaining?: number;
    onChange: (id: number, dates: TaskDates, action: DateAction) => void;
    onLink: (from: number, to: number) => void;
    onRemoveLink?: (edge: Dependency) => void;
    onExplain: (id: number) => void;
}
type Drag = { id: number; action: DateAction | 'link'; x: number; delta: number; y: number };
type DateRange = { id: number; start: number; end: number; x: number };

function ticks(start: number, end: number, scale: Scale, locale: string) {
    const labels: { x: number; label: string }[] = [];
    const format = new Intl.DateTimeFormat(locale, {
        timeZone: 'UTC',
        month: 'short',
        ...(scale === 'month' ? { year: 'numeric' } : { day: 'numeric' }),
    });
    let x = start;
    if (scale === 'week') x -= (((x + 3) % 7) + 7) % 7;
    if (scale === 'month' || scale === 'quarter') {
        const date = new Date(x * 86400000);
        const month = date.getUTCMonth();
        x = Date.UTC(date.getUTCFullYear(), scale === 'month' ? month : month - (month % 3), 1) / 86400000;
    }
    while (x <= end && labels.length < 4000) {
        const d = new Date(x * 86400000);
        const label =
            scale === 'day'
                ? String(d.getUTCDate())
                : scale === 'quarter'
                  ? `Q${1 + Math.floor(d.getUTCMonth() / 3)} ${d.getUTCFullYear()}`
                  : format.format(d);
        labels.push({ x, label });
        if (scale === 'day' || scale === 'week') x += scale === 'day' ? 1 : 7;
        else x = Date.UTC(d.getUTCFullYear(), d.getUTCMonth() + (scale === 'month' ? 1 : 3), 1) / 86400000;
    }
    return labels;
}

export function Gantt({
    items,
    todayRequest,
    rows,
    today,
    scale,
    columns,
    daysOff,
    showWeekends = true,
    colorBy = 'epic',
    links,
    critical,
    baseline,
    journalSnapshot,
    canExplain,
    saving,
    explaining,
    onChange,
    onLink,
    onRemoveLink,
    onExplain,
}: Props) {
    const { t, locale } = useTranslation();
    const [drag, setDrag] = useState<Drag | null>(null);
    const [range, setRange] = useState<DateRange | null>(null);
    const [source, setSource] = useState<number>();
    const linking = rows.find((row) => row.id === source && row.link);
    function adjust(e: KeyboardEvent, row: OutlineTask, action: DateAction) {
        if (!row.edit || (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight')) return;
        e.preventDefault();
        if (!saving && !e.repeat)
            onChange(row.id, moveDates(row, e.key === 'ArrowLeft' ? -1 : 1, action, today), action);
    }
    const px = scales[scale];
    const dates = [...rows, ...baseline.values()]
        .flatMap((r) => [r.start, r.end])
        .filter((d): d is string => Boolean(d))
        .map(day);
    dates.push(day(today));
    const start = Math.min(...dates) - Math.ceil(420 / px);
    const end = Math.max(...dates) + Math.ceil(1080 / px);
    const width = (end - start + 1) * px;
    const scroll = useRef<HTMLDivElement>(null);
    const [viewport, setViewport] = useState(0);
    useEffect(() => {
        const el = scroll.current;
        if (!el) return;
        const observer = new ResizeObserver(() => setViewport(el.clientWidth));
        observer.observe(el);
        return () => observer.disconnect();
    }, []);
    const details = viewport >= 640 ? columns : [];
    const frozen = Math.min(260 + details.length * 104, Math.round(viewport * (details.length ? 0.58 : 0.44)));
    const columnWidth = Math.min(104, Math.floor(Math.max(0, frozen - 128) / Math.max(1, details.length)));
    const chartWidth = viewport - frozen;
    const previousWidth = useRef(0);
    const todayX = (day(today) - start) * px;
    useEffect(() => {
        previousWidth.current = 0;
    }, [todayRequest, todayX, scale]);
    useEffect(() => {
        const el = scroll.current;
        if (!el || !chartWidth) return;
        const center = previousWidth.current ? el.scrollLeft + previousWidth.current / 2 : todayX;
        el.scrollLeft = Math.max(0, center - chartWidth / 2);
        previousWidth.current = chartWidth;
    }, [todayRequest, todayX, scale, chartWidth]);
    const axis = ticks(start, start + Math.ceil(width / px), scale, locale);
    const weekendOffset = ((((start + 3) % 7) + 7) % 7) * -px;
    const bounds = (r: TaskDates) => {
        const x = day(r.start ?? r.end ?? today);
        return { left: (x - start) * px, width: Math.max(16, (day(r.end ?? r.start ?? today) - x + 1) * px) };
    };
    const bars = new Map(
        rows.map((row, i) => {
            const dates =
                drag?.id === row.id && drag.action !== 'link' ? moveDates(row, drag.delta, drag.action, today) : row;
            return [row.id, { ...bounds(dates), y: i * 44 + 21, dates }];
        }),
    );
    function begin(e: PointerEvent, id: number, action: Drag['action']) {
        if (saving || e.button !== 0) return;
        e.preventDefault();
        setSource(undefined);
        e.currentTarget.setPointerCapture(e.pointerId);
        setDrag({ id, action, x: e.clientX, delta: 0, y: 0 });
    }
    function finish(e: PointerEvent) {
        if (!drag) return;
        setDrag(null);
        const task = rows.find((r) => r.id === drag.id);
        if (!task) return;
        if (drag.action === 'link') {
            const target = Number(
                document.elementFromPoint(e.clientX, e.clientY)?.closest('[data-task]')?.getAttribute('data-task'),
            );
            if (target && target !== task.id) onLink(task.id, target);
        } else if (task.edit && !saving && Math.abs(e.clientX - drag.x) >= 6) {
            const delta = Math.round((e.clientX - drag.x) / px);
            if (delta) onChange(task.id, moveDates(task, delta, drag.action, today), drag.action);
        }
    }
    function rangeDay(event: PointerEvent<HTMLDivElement>) {
        const x = event.clientX - event.currentTarget.getBoundingClientRect().left;
        return Math.min(end, Math.max(start, start + Math.floor(x / px)));
    }
    return (
        <div
            onKeyDown={(e) => {
                if (e.key === 'Escape') setSource(undefined);
            }}
            ref={scroll}
            className="h-[max(16rem,calc(100dvh-22rem))] max-w-full overflow-auto rounded-md border border-[var(--border-default)] text-xs select-none md:h-[max(22rem,calc(100dvh-17rem))]"
            style={{ scrollPaddingLeft: frozen }}
            onPointerMove={(e) => {
                if (drag)
                    setDrag({
                        ...drag,
                        delta: Math.round((e.clientX - drag.x) / px),
                        y: e.clientY - e.currentTarget.getBoundingClientRect().top + e.currentTarget.scrollTop - 40,
                    });
            }}
            onPointerUp={finish}
            onPointerCancel={() => setDrag(null)}
        >
            <div style={{ width: width + frozen }} className="relative min-h-full pb-16">
                <div className="sticky top-0 z-20 flex h-10 items-center border-b bg-[var(--bg-subtle)]">
                    <div
                        role="status"
                        style={{ width: frozen }}
                        className="sticky left-0 z-10 flex h-full shrink-0 items-center border-r border-[var(--border-default)] bg-[var(--bg-subtle)] font-medium"
                    >
                        <span
                            className="flex-1 truncate px-2"
                            title={linking && t('planning.chooseTarget', { key: linking.key })}
                        >
                            {linking
                                ? t('planning.chooseTarget', { key: linking.key })
                                : `${t('projectUi.work')} · ${rows.length}`}
                        </span>
                        {details.map((column) => (
                            <span
                                key={column}
                                title={t(timelineColumns[column])}
                                style={{ width: columnWidth }}
                                className="shrink-0 truncate border-l border-[var(--border-default)] px-2 leading-10"
                            >
                                {t(timelineColumns[column])}
                            </span>
                        ))}
                    </div>
                    <div className="relative h-full flex-1 overflow-hidden">
                        {axis.map((mark) => (
                            <span
                                key={mark.x}
                                title={iso(mark.x)}
                                style={{ left: (mark.x - start) * px }}
                                className="absolute top-3 pl-1 whitespace-nowrap"
                            >
                                {mark.label}
                            </span>
                        ))}
                    </div>
                </div>
                <div
                    className="pointer-events-none absolute top-10 bottom-0 overflow-hidden"
                    style={{
                        width,
                        left: frozen,
                        ...(showWeekends
                            ? {
                                  backgroundImage: `linear-gradient(to right, transparent ${5 * px}px, var(--bg-subtle) ${5 * px}px)`,
                                  backgroundSize: `${7 * px}px 100%`,
                                  backgroundPositionX: weekendOffset,
                              }
                            : {}),
                    }}
                >
                    {daysOff.map((date) => {
                        const offset = day(date) - start;
                        return (
                            offset >= 0 &&
                            offset <= end - start && (
                                <div
                                    key={date}
                                    aria-hidden="true"
                                    style={{ left: offset * px, width: px }}
                                    className="absolute inset-y-0 bg-[var(--warning-bg)]"
                                />
                            )
                        );
                    })}
                    {axis.map((mark) => (
                        <div
                            key={mark.x}
                            style={{ left: (mark.x - start) * px }}
                            className="absolute inset-y-0 border-l border-[var(--border-default)] opacity-60"
                        />
                    ))}
                    <div
                        className="absolute inset-y-0 border-l-2 border-[var(--accent-primary)] before:absolute before:-left-1.5 before:border-x-[5px] before:border-t-[7px] before:border-x-transparent before:border-t-[var(--accent-primary)]"
                        style={{ left: todayX }}
                    />
                    <svg width={width} height={rows.length * 44} aria-hidden={!onRemoveLink}>
                        <defs>
                            <marker id="arrow" markerWidth="7" markerHeight="7" refX="6" refY="3" orient="auto">
                                <path d="M0 0L6 3L0 6Z" fill="currentColor" />
                            </marker>
                        </defs>
                        {links.map((edge) => {
                            const a = bars.get(edge.from),
                                b = bars.get(edge.to);
                            if (!a || !b) return null;
                            const dep = edge.dependencyType ?? 'fs';
                            const srcX = dep === 'ss' || dep === 'sf' ? a.left : a.left + a.width;
                            const dstX = dep === 'ff' || dep === 'sf' ? b.left + b.width : b.left;
                            const srcOut = dep === 'ss' || dep === 'sf' ? srcX - 12 : srcX + 12;
                            const dstIn = dep === 'ff' || dep === 'sf' ? dstX + 12 : dstX - 12;
                            const mid = a.y + (a.y < b.y ? 21 : -21);
                            const path = `M${srcX} ${a.y}H${srcOut}V${mid}H${dstIn}V${b.y}H${dstX}`;
                            const badgeText = formatDependencyLabel(edge);
                            return (
                                <g key={edge.id}>
                                    <path
                                        d={path}
                                        markerEnd="url(#arrow)"
                                        fill="none"
                                        stroke="currentColor"
                                        strokeDasharray={dep === 'fs' ? undefined : '4 2'}
                                        opacity="0.6"
                                    />
                                    {badgeText ? (
                                        <text
                                            x={Math.max(20, (srcOut + dstIn) / 2)}
                                            y={mid + 4}
                                            textAnchor="middle"
                                            fill="currentColor"
                                            stroke="var(--bg-canvas)"
                                            strokeWidth={4}
                                            paintOrder="stroke"
                                            className="font-mono text-[10px] font-semibold"
                                        >
                                            {badgeText}
                                        </text>
                                    ) : null}
                                    {onRemoveLink && !saving && (
                                        <path
                                            d={path}
                                            fill="none"
                                            stroke="transparent"
                                            strokeWidth={10}
                                            className="pointer-events-auto cursor-pointer"
                                            onClick={() => onRemoveLink(edge)}
                                        >
                                            <title>{t('planning.removeLink')}</title>
                                        </path>
                                    )}
                                </g>
                            );
                        })}
                        {drag?.action === 'link' && bars.has(drag.id) && (
                            <line
                                x1={bars.get(drag.id)!.left + bars.get(drag.id)!.width}
                                y1={bars.get(drag.id)!.y}
                                x2={bars.get(drag.id)!.left + bars.get(drag.id)!.width + drag.delta * px}
                                y2={drag.y || bars.get(drag.id)!.y}
                                stroke="currentColor"
                                strokeDasharray="5 3"
                                markerEnd="url(#arrow)"
                            />
                        )}
                    </svg>
                </div>
                {rows.map((row) => {
                    const bar = bars.get(row.id)!;
                    const item = items?.get(row.id);
                    const snapshot = baseline.get(row.id);
                    const label = [
                        row.key,
                        `${bar.dates.start ?? '—'} → ${bar.dates.end ?? '—'}`,
                        critical.has(row.id) && t('planning.critical'),
                        snapshot &&
                            (snapshot.start || snapshot.end) &&
                            `${t('planning.baseline')}: ${snapshot.start ?? '—'} → ${snapshot.end ?? '—'}`,
                    ]
                        .filter(Boolean)
                        .join(' · ');
                    const action = linking
                        ? linking.id === row.id
                            ? t('common.cancel')
                            : t('planning.target')
                        : t('planning.explain');
                    const resolveBarColor = () => {
                        if (colorBy === 'status' && item) {
                            if (item.status.category === 'done') return 'bg-emerald-600';
                            if (item.status.category === 'in_progress') return 'bg-blue-600';
                            return 'bg-slate-500';
                        }
                        if (colorBy === 'priority' && item) {
                            const slug = item.priority.slug.toLowerCase();
                            if (slug === 'highest' || slug === 'high') return 'bg-rose-600';
                            if (slug === 'medium') return 'bg-amber-600';
                            return 'bg-teal-600';
                        }
                        if (colorBy === 'type' && item) {
                            const slug = item.issue_type.slug.toLowerCase();
                            if (slug === 'bug') return 'bg-rose-600';
                            if (slug === 'story') return 'bg-emerald-600';
                            if (slug === 'epic') return 'bg-violet-600';
                            return 'bg-blue-600';
                        }
                        return critical.has(row.id) ? 'bg-red-600' : row.epic ? 'bg-violet-600' : 'bg-blue-600';
                    };
                    const color = `${resolveBarColor()}${
                        critical.has(row.id) && colorBy !== 'epic' ? ' ring-2 ring-red-500' : ''
                    }`;
                    return (
                        <div
                            key={row.id}
                            data-task={row.id}
                            className="flex h-11 border-b border-[var(--border-default)] hover:bg-sky-500/5"
                        >
                            <div
                                className="sticky left-0 z-10 flex shrink-0 items-center border-r border-[var(--border-default)] bg-[var(--bg-canvas)]"
                                style={{ width: frozen }}
                            >
                                <div
                                    className="flex min-w-0 flex-1 items-center pr-1"
                                    style={{ paddingLeft: Math.min(frozen * 0.18, 8 + Math.min(8, row.depth) * 13) }}
                                >
                                    <Link
                                        title={`${row.key} · ${row.summary}`}
                                        href={`/browse/${row.key}`}
                                        data-issue-preview={row.id}
                                        className={`truncate hover:underline ${row.epic ? 'font-bold' : ''}`}
                                    >
                                        {row.key} · {row.summary}
                                    </Link>
                                    <Tooltip delayDuration={200}>
                                        <TooltipTrigger asChild>
                                            <button
                                                type="button"
                                                className="ml-auto max-w-1/2 shrink-0 truncate px-1 text-[var(--text-muted)] hover:text-[var(--accent-fg)] disabled:opacity-50"
                                                aria-label={`${action} · ${label}`}
                                                disabled={!linking && (!canExplain || explaining === row.id)}
                                                onClick={() => {
                                                    if (!linking) return onExplain(row.id);
                                                    setSource(undefined);
                                                    if (linking.id !== row.id) onLink(linking.id, row.id);
                                                }}
                                            >
                                                {linking ? action : <CircleHelp className="size-3.5" />}
                                            </button>
                                        </TooltipTrigger>
                                        <TooltipContent>{action}</TooltipContent>
                                    </Tooltip>
                                </div>
                                {details.map((column) => {
                                    const sVar = dateVarianceDays(row.start, snapshot?.start);
                                    const eVar = dateVarianceDays(row.end, snapshot?.end);
                                    const actualDur =
                                        row.start && row.end
                                            ? Math.max(0, Math.round(day(row.end) - day(row.start)) + 1)
                                            : null;
                                    const baseDur =
                                        snapshot?.start && snapshot?.end
                                            ? Math.max(0, Math.round(day(snapshot.end) - day(snapshot.start)) + 1)
                                            : null;
                                    const dVar = actualDur !== null && baseDur !== null ? actualDur - baseDur : null;
                                    const fmtVar = (v: number | null) =>
                                        v === null ? '—' : `${v > 0 ? '+' : ''}${v}d`;
                                    const value =
                                        column === 'status'
                                            ? item?.status.name
                                            : column === 'assignee'
                                              ? (item?.assignee?.name ?? (item && t('agile.board.unassigned')))
                                              : column === 'start'
                                                ? row.start
                                                : column === 'end'
                                                  ? row.end
                                                  : column === 'startVar'
                                                    ? fmtVar(sVar)
                                                    : column === 'finishVar'
                                                      ? fmtVar(eVar)
                                                      : fmtVar(dVar);
                                    const isLateVar =
                                        (column === 'startVar' && sVar !== null && sVar > 0) ||
                                        (column === 'finishVar' && eVar !== null && eVar > 0) ||
                                        (column === 'durationVar' && dVar !== null && dVar > 0);
                                    return (
                                        <span
                                            key={column}
                                            style={{ width: columnWidth }}
                                            title={value ?? undefined}
                                            className={`shrink-0 truncate border-l border-[var(--border-subtle)] px-2 leading-[44px] ${
                                                isLateVar
                                                    ? 'font-mono font-semibold text-rose-600 dark:text-rose-400'
                                                    : ''
                                            }`}
                                        >
                                            {column === 'status' && item ? (
                                                <StatusBadge name={item.status.name} category={item.status.category} />
                                            ) : (
                                                (value ?? '—')
                                            )}
                                        </span>
                                    );
                                })}
                            </div>
                            <div
                                className={`relative flex-1 ${row.edit && !saving ? 'cursor-crosshair' : ''}`}
                                onPointerDown={(event) => {
                                    if (
                                        !row.edit ||
                                        saving ||
                                        event.button !== 0 ||
                                        event.target !== event.currentTarget
                                    )
                                        return;
                                    if (linking || range) return;
                                    const date = rangeDay(event);
                                    event.currentTarget.setPointerCapture(event.pointerId);
                                    setRange({ id: row.id, start: date, end: date, x: event.clientX });
                                }}
                                onPointerMove={(event) => {
                                    if (range?.id === row.id) setRange({ ...range, end: rangeDay(event) });
                                }}
                                onPointerUp={(event) => {
                                    if (range?.id !== row.id || !event.currentTarget.hasPointerCapture(event.pointerId))
                                        return;
                                    setRange(null);
                                    const dates = draggedDateRange(
                                        range.start,
                                        rangeDay(event),
                                        Math.abs(event.clientX - range.x),
                                    );
                                    if (dates && row.edit && !saving) onChange(row.id, dates, 'move');
                                }}
                                onLostPointerCapture={() => setRange(null)}
                            >
                                {range?.id === row.id && (
                                    <div
                                        className="pointer-events-none absolute inset-y-1 z-10 rounded border border-[var(--accent-primary)] bg-[var(--accent-subtle)]/70"
                                        style={bounds({
                                            start: iso(Math.min(range.start, range.end)),
                                            end: iso(Math.max(range.start, range.end)),
                                        })}
                                    />
                                )}
                                {snapshot && (snapshot.start || snapshot.end) && (
                                    <div
                                        title={`${t('planning.baseline')}: ${snapshot.start ?? '—'} → ${snapshot.end ?? '—'}`}
                                        style={bounds(snapshot)}
                                        className="absolute bottom-1 h-1.5 rounded bg-slate-400/90"
                                    />
                                )}
                                {(() => {
                                    const hist = journalSnapshot?.get(row.id);
                                    if (!hist || !hist.existed || (!hist.start && !hist.end)) return null;
                                    return (
                                        <div
                                            title={`${t('planning.journalCompare')}: ${hist.start ?? '—'} → ${hist.end ?? '—'} (${hist.statusName ?? ''})`}
                                            style={bounds(hist)}
                                            className="pointer-events-none absolute top-1 h-1.5 rounded border border-amber-500 bg-amber-400/50"
                                        />
                                    );
                                })()}
                                {row.deadlineDate && (
                                    <div
                                        title={`${t('planning.deadlineDate')}: ${row.deadlineDate}`}
                                        style={{ left: (day(row.deadlineDate) - start) * px + px / 2 - 5 }}
                                        className="pointer-events-none absolute top-1.5 z-10 size-2.5 rotate-45 border border-rose-600 bg-rose-500/80"
                                    />
                                )}
                                <div
                                    className={`absolute top-2.5 flex h-[22px] rounded ${color} ${!bar.dates.start && !bar.dates.end ? 'opacity-40' : ''} ${row.isInactive ? 'opacity-45 line-through ring-1 ring-dashed ring-slate-400' : ''} ${row.isMilestone ? 'rounded-none' : ''}`}
                                    style={{ left: bar.left, width: bar.width }}
                                    title={label}
                                >
                                    {row.edit && (
                                        <button
                                            aria-label={`${t('planning.start')} · ${label}`}
                                            aria-disabled={saving}
                                            aria-keyshortcuts="ArrowLeft ArrowRight"
                                            onKeyDown={(e) => adjust(e, row, 'start')}
                                            className="w-1.5 shrink-0 touch-none cursor-ew-resize rounded-l bg-black/25"
                                            onPointerDown={(e) => begin(e, row.id, 'start')}
                                        />
                                    )}
                                    <button
                                        aria-label={label}
                                        aria-disabled={!row.edit || saving}
                                        className={`min-w-0 flex-1 truncate text-white ${row.edit ? 'touch-none cursor-grab' : ''}`}
                                        aria-keyshortcuts={row.edit ? 'ArrowLeft ArrowRight' : undefined}
                                        onKeyDown={(e) => adjust(e, row, 'move')}
                                        onPointerDown={(e) => row.edit && begin(e, row.id, 'move')}
                                    >
                                        {bar.width > 65 && row.key}
                                    </button>
                                    {row.edit && (
                                        <button
                                            aria-label={`${t('planning.end')} · ${label}`}
                                            aria-disabled={saving}
                                            aria-keyshortcuts="ArrowLeft ArrowRight"
                                            onKeyDown={(e) => adjust(e, row, 'end')}
                                            className="w-1.5 shrink-0 touch-none cursor-ew-resize rounded-r bg-black/25"
                                            onPointerDown={(e) => begin(e, row.id, 'end')}
                                        />
                                    )}
                                    {row.link && (
                                        <button
                                            aria-label={`${t('planning.link')} · ${row.key}`}
                                            aria-pressed={linking?.id === row.id}
                                            onClick={(e) => {
                                                if (e.detail === 0)
                                                    setSource(linking?.id === row.id ? undefined : row.id);
                                            }}
                                            title={t('planning.link')}
                                            onPointerDown={(e) => begin(e, row.id, 'link')}
                                            className="absolute top-1 -right-3 size-3.5 touch-none cursor-crosshair rounded-full border-2 border-blue-600 bg-white"
                                        />
                                    )}
                                </div>
                                {drag?.id === row.id && (
                                    <span
                                        className="pointer-events-none absolute z-10 rounded bg-slate-900 p-1 text-white"
                                        style={{ left: bar.left + bar.width + 16, top: 6 }}
                                    >
                                        {drag.action === 'link' ? t('planning.link') : label}
                                    </span>
                                )}
                            </div>
                        </div>
                    );
                })}
            </div>
        </div>
    );
}
