import { Link } from '@inertiajs/react';
import { ChevronDown, ChevronRight, ChevronsDownUp, ChevronsUpDown, CircleHelp } from 'lucide-react';
import { Tooltip, TooltipTrigger, TooltipContent } from '@/components/ui/tooltip';
import { useState, useRef, useEffect, useMemo, type KeyboardEvent, type MouseEvent, type PointerEvent } from 'react';
import { IssueMenuButton } from '@/components/issues/IssueActionMenu';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { getInitials } from '@/lib/utils';
import type { TableIssueRowDto } from '@/types/views';
import { IssueTypeIcon, StatusBadge } from '@/components/icons/JiraIcons';
import { useTranslation } from '@/i18n';
import {
    clickedDateRange,
    dateVarianceDays,
    day,
    draggedDateRange,
    formatDependencyLabel,
    iso,
    moveDates,
    rollupDates,
    type BaselineRow,
    type DateAction,
    type Dependency,
    type JournalSnapshotRow,
    type OutlineTask,
    type TaskDates,
} from '@/lib/views/scheduling';

const ROW = 40;
const COLUMN = 120;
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
    onOpenMenu?: (event: MouseEvent<HTMLElement>, row: OutlineTask) => void;
}
type Drag = { id: number; action: DateAction | 'link'; x: number; delta: number; y: number };
type DateRange = { id: number; start: number; end: number; x: number };

/** Two header lines: the units of the scale, and the month or year they belong to. */
function axisMarks(start: number, end: number, scale: Scale, locale: string) {
    const dated = (options: Intl.DateTimeFormatOptions) =>
        new Intl.DateTimeFormat(locale, { timeZone: 'UTC', ...options });
    const byMonth = scale === 'day' || scale === 'week';
    const month = dated({ month: 'short' });
    const group = dated(byMonth ? { month: 'long', year: 'numeric' } : { year: 'numeric' });
    const units: { x: number; label: string }[] = [];
    const groups: { x: number; label: string }[] = [];
    const at = (year: number, index: number) => Date.UTC(year, index, 1) / 86400000;
    const first = new Date(start * 86400000);
    let x = start;
    if (scale === 'week') x -= (((x + 3) % 7) + 7) % 7;
    if (!byMonth) {
        const index = first.getUTCMonth();
        x = at(first.getUTCFullYear(), scale === 'month' ? index : index - (index % 3));
    }
    while (x <= end && units.length < 4000) {
        const d = new Date(x * 86400000);
        const label = byMonth
            ? String(d.getUTCDate())
            : scale === 'month'
              ? month.format(d)
              : `Q${1 + Math.floor(d.getUTCMonth() / 3)}`;
        units.push({ x, label });
        if (byMonth) x += scale === 'day' ? 1 : 7;
        else x = at(d.getUTCFullYear(), d.getUTCMonth() + (scale === 'month' ? 1 : 3));
    }
    x = at(first.getUTCFullYear(), byMonth ? first.getUTCMonth() : 0);
    while (x <= end) {
        const d = new Date(x * 86400000);
        groups.push({ x, label: group.format(d) });
        x = at(d.getUTCFullYear() + (byMonth ? 0 : 1), byMonth ? d.getUTCMonth() + 1 : 0);
    }
    return { units, groups };
}

export function Gantt({
    items,
    todayRequest,
    rows: allRows,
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
    onOpenMenu,
}: Props) {
    const { t, locale } = useTranslation();
    const [drag, setDrag] = useState<Drag | null>(null);
    const [range, setRange] = useState<DateRange | null>(null);
    const [source, setSource] = useState<number>();
    const [hover, setHover] = useState<{ id: number; day: number } | null>(null);
    const [collapsed, setCollapsed] = useState<ReadonlySet<number>>(new Set());
    const parents = useMemo(
        () => new Set(allRows.filter((row, i) => (allRows[i + 1]?.depth ?? 0) > row.depth).map((row) => row.id)),
        [allRows],
    );
    const rows = useMemo(() => {
        let hiddenBelow = Infinity;
        return allRows.filter((row) => {
            if (row.depth > hiddenBelow) return false;
            hiddenBelow = collapsed.has(row.id) ? row.depth : Infinity;
            return true;
        });
    }, [allRows, collapsed]);
    const rollups = useMemo(() => rollupDates(allRows), [allRows]);
    const allCollapsed = parents.size > 0 && [...parents].every((id) => collapsed.has(id));
    function toggle(id: number) {
        const next = new Set(collapsed);
        if (!next.delete(id)) next.add(id);
        setCollapsed(next);
    }
    const linking = rows.find((row) => row.id === source && row.link);
    function adjust(e: KeyboardEvent, row: OutlineTask, action: DateAction) {
        if (!row.edit || (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight')) return;
        e.preventDefault();
        if (!saving && !e.repeat)
            onChange(row.id, moveDates(row, e.key === 'ArrowLeft' ? -1 : 1, action, today), action);
    }
    const px = scales[scale];
    const dates = [...allRows, ...baseline.values()]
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
    const frozen = Math.min(280 + details.length * COLUMN, Math.round(viewport * (details.length ? 0.58 : 0.44)));
    const columnWidth = Math.min(COLUMN, Math.floor(Math.max(0, frozen - 210) / Math.max(1, details.length)));
    const chartWidth = viewport - frozen;
    const previousWidth = useRef(0);
    const todayX = (day(today) - start) * px;
    useEffect(() => {
        previousWidth.current = 0;
    }, [todayRequest, todayX, scale]);
    useEffect(() => {
        const el = scroll.current;
        if (!el || !chartWidth) return;
        // Open near today with most of the room for what comes next.
        el.scrollLeft = previousWidth.current
            ? el.scrollLeft + (previousWidth.current - chartWidth) / 2
            : Math.max(0, todayX - chartWidth / 4);
        previousWidth.current = chartWidth;
    }, [todayRequest, todayX, scale, chartWidth]);
    const axis = axisMarks(start, start + Math.ceil(width / px), scale, locale);
    const weekendOffset = ((((start + 3) % 7) + 7) % 7) * -px;
    const bounds = (r: TaskDates) => {
        const x = day(r.start ?? r.end ?? today);
        return { left: (x - start) * px, width: Math.max(16, (day(r.end ?? r.start ?? today) - x + 1) * px) };
    };
    const bars = new Map(
        rows.flatMap((row, i) => {
            const span = !row.start && !row.end ? rollups.get(row.id) : undefined;
            if (!row.start && !row.end && !span) return [];
            const dates =
                drag?.id === row.id && drag.action !== 'link'
                    ? moveDates(row, drag.delta, drag.action, today)
                    : (span ?? row);
            return [[row.id, { ...bounds(dates), y: i * ROW + ROW / 2, dates, rollup: !!span }] as const];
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
            className="scrollbar-thin min-h-0 max-w-full flex-1 overflow-auto text-xs select-none"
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
            <div style={{ width: width + frozen }} className="relative flex min-h-full flex-col">
                <div className="sticky top-0 z-20 flex h-10 shrink-0 items-center border-b border-[var(--border-default)] bg-[var(--bg-subtle)]">
                    <div
                        role="status"
                        style={{ width: frozen }}
                        className="sticky left-0 z-10 flex h-full shrink-0 items-center border-r border-[var(--border-default)] bg-[var(--bg-subtle)] font-medium"
                    >
                        {parents.size > 0 && !linking && (
                            <button
                                type="button"
                                className="ml-1.5 shrink-0 cursor-pointer rounded p-1 text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                                aria-label={t(allCollapsed ? 'planning.expandAll' : 'planning.collapseAll')}
                                title={t(allCollapsed ? 'planning.expandAll' : 'planning.collapseAll')}
                                data-testid="timeline-collapse-all"
                                onClick={() => setCollapsed(allCollapsed ? new Set() : parents)}
                            >
                                {allCollapsed ? (
                                    <ChevronsUpDown className="size-3.5" />
                                ) : (
                                    <ChevronsDownUp className="size-3.5" />
                                )}
                            </button>
                        )}
                        <span
                            className="flex-1 truncate px-2"
                            title={linking && t('planning.chooseTarget', { key: linking.key })}
                        >
                            {linking
                                ? t('planning.chooseTarget', { key: linking.key })
                                : `${t('projectUi.work')} · ${allRows.length}`}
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
                    <div className="relative h-full flex-1 overflow-clip">
                        {axis.groups.map((mark, i) => (
                            <div
                                key={mark.x}
                                style={{
                                    left: (mark.x - start) * px,
                                    width: ((axis.groups[i + 1]?.x ?? end + 1) - mark.x) * px,
                                }}
                                className="absolute top-0 h-5 overflow-clip border-l border-[var(--border-default)] leading-5 font-medium text-[var(--text-secondary)]"
                            >
                                <span
                                    style={{ left: frozen }}
                                    className="sticky inline-block px-1.5 whitespace-nowrap first-letter:uppercase"
                                >
                                    {mark.label}
                                </span>
                            </div>
                        ))}
                        {axis.units.map((mark) => (
                            <span
                                key={mark.x}
                                title={iso(mark.x)}
                                style={{ left: (mark.x - start) * px }}
                                className="absolute top-5 pl-1.5 leading-5 whitespace-nowrap text-[var(--text-muted)]"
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
                        ...(showWeekends && scale !== 'quarter'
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
                    {axis.units.map((mark) => (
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
                    <svg
                        className="relative z-[1]"
                        width={width}
                        height={rows.length * ROW}
                        aria-hidden={!onRemoveLink}
                    >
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
                            const mid = a.y + (a.y < b.y ? ROW / 2 : -ROW / 2);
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
                    const bar = bars.get(row.id);
                    const undated = !row.start && !row.end;
                    const editable = row.edit && !saving;
                    const ghostDay = hover?.id === row.id ? hover.day : day(today);
                    const item = items?.get(row.id);
                    const snapshot = baseline.get(row.id);
                    const label = [
                        row.key,
                        bar ? `${bar.dates.start ?? '—'} → ${bar.dates.end ?? '—'}` : t('planning.noDates'),
                        bar?.rollup && t('planning.rollup'),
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
                            data-issue-menu-row=""
                            style={{ height: ROW }}
                            className="group/row flex shrink-0 border-b border-[var(--border-subtle)] hover:bg-[var(--bg-hover)] data-[menu-open]:bg-[var(--bg-hover)]"
                            onContextMenu={onOpenMenu && ((event) => onOpenMenu(event, row))}
                        >
                            <div
                                className="sticky left-0 z-10 flex shrink-0 items-center border-r border-[var(--border-default)] bg-[var(--bg-canvas)] group-hover/row:bg-[var(--bg-hover)] group-data-[menu-open]/row:bg-[var(--bg-hover)]"
                                style={{ width: frozen }}
                            >
                                <div
                                    className="flex min-w-0 flex-1 items-center gap-1.5 pr-1"
                                    style={{ paddingLeft: Math.min(frozen * 0.18, 6 + Math.min(8, row.depth) * 14) }}
                                >
                                    {parents.has(row.id) ? (
                                        <button
                                            type="button"
                                            className="shrink-0 cursor-pointer rounded p-0.5 text-[var(--text-muted)] hover:bg-[var(--bg-subtle)] hover:text-[var(--text-primary)]"
                                            aria-expanded={!collapsed.has(row.id)}
                                            aria-label={`${t(collapsed.has(row.id) ? 'planning.expand' : 'planning.collapse')} · ${row.key}`}
                                            onClick={() => toggle(row.id)}
                                        >
                                            {collapsed.has(row.id) ? (
                                                <ChevronRight className="size-3.5" />
                                            ) : (
                                                <ChevronDown className="size-3.5" />
                                            )}
                                        </button>
                                    ) : (
                                        parents.size > 0 && <span className="w-[18px] shrink-0" />
                                    )}
                                    {item && (
                                        <IssueTypeIcon
                                            slug={item.issue_type.slug}
                                            icon={item.issue_type.icon}
                                            color={item.issue_type.color}
                                            size={14}
                                        />
                                    )}
                                    <Link
                                        title={`${row.key} · ${row.summary}`}
                                        href={`/browse/${row.key}`}
                                        data-issue-preview={row.id}
                                        className="flex min-w-0 flex-1 items-baseline gap-1.5 text-[13px] hover:underline"
                                    >
                                        <span className="shrink-0 text-xs text-[var(--text-muted)]">{row.key}</span>
                                        <span className={`truncate ${row.epic ? 'font-semibold' : ''}`}>
                                            {row.summary}
                                        </span>
                                    </Link>
                                    <span
                                        className={`shrink-0 items-center ${
                                            linking || explaining === row.id
                                                ? 'flex'
                                                : 'hidden group-focus-within/row:flex group-hover/row:flex group-data-[menu-open]/row:flex'
                                        }`}
                                    >
                                        {(linking || canExplain) && (
                                            <Tooltip delayDuration={200}>
                                                <TooltipTrigger asChild>
                                                    <button
                                                        type="button"
                                                        className="cursor-pointer rounded px-1 py-0.5 text-[var(--text-muted)] hover:bg-[var(--bg-subtle)] hover:text-[var(--accent-fg)] disabled:opacity-50"
                                                        aria-label={`${action} · ${label}`}
                                                        disabled={!linking && explaining === row.id}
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
                                        )}
                                        {onOpenMenu && !linking && (
                                            <IssueMenuButton
                                                issueKey={row.key}
                                                onOpen={(event) => onOpenMenu(event, row)}
                                            />
                                        )}
                                    </span>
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
                                            className={`flex h-full shrink-0 items-center overflow-hidden border-l border-[var(--border-subtle)] px-1.5 ${
                                                isLateVar
                                                    ? 'font-mono font-semibold text-rose-600 dark:text-rose-400'
                                                    : ''
                                            }`}
                                        >
                                            {column === 'status' && item ? (
                                                <StatusBadge
                                                    name={item.status.name}
                                                    category={item.status.category}
                                                    className="px-1.5 text-[10px] tracking-normal"
                                                />
                                            ) : column === 'assignee' && item?.assignee ? (
                                                <>
                                                    <Avatar className="mr-1.5 size-5 shrink-0">
                                                        {item.assignee.avatar_url && (
                                                            <AvatarImage src={item.assignee.avatar_url} alt="" />
                                                        )}
                                                        <AvatarFallback className="bg-[var(--accent-primary)] text-[8px] text-white">
                                                            {getInitials(item.assignee.name)}
                                                        </AvatarFallback>
                                                    </Avatar>
                                                    <span className="truncate">{value}</span>
                                                </>
                                            ) : (
                                                <span
                                                    className={`truncate ${
                                                        column === 'assignee' || !value || value === '—'
                                                            ? 'text-[var(--text-muted)]'
                                                            : ''
                                                    }`}
                                                >
                                                    {value ?? '—'}
                                                </span>
                                            )}
                                        </span>
                                    );
                                })}
                            </div>
                            <div
                                className={`relative flex-1 ${editable ? 'cursor-crosshair' : ''}`}
                                onPointerLeave={() => setHover(null)}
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
                                    if (range?.id === row.id) return setRange({ ...range, end: rangeDay(event) });
                                    if (!undated || !editable || linking || drag || event.pointerType === 'touch')
                                        return;
                                    const date = rangeDay(event);
                                    if (hover?.id !== row.id || hover.day !== date) setHover({ id: row.id, day: date });
                                }}
                                onPointerUp={(event) => {
                                    if (range?.id !== row.id || !event.currentTarget.hasPointerCapture(event.pointerId))
                                        return;
                                    setRange(null);
                                    setHover(null);
                                    if (!editable) return;
                                    const distance = Math.abs(event.clientX - range.x);
                                    const dates = draggedDateRange(range.start, rangeDay(event), distance);
                                    if (dates) onChange(row.id, dates, 'move');
                                    else if (undated && distance < 6 && event.pointerType !== 'touch')
                                        onChange(row.id, clickedDateRange(range.start, scale), 'move');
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
                                        className="absolute bottom-0.5 h-1 rounded bg-slate-400/90"
                                    />
                                )}
                                {(() => {
                                    const hist = journalSnapshot?.get(row.id);
                                    if (!hist || !hist.existed || (!hist.start && !hist.end)) return null;
                                    return (
                                        <div
                                            title={`${t('planning.journalCompare')}: ${hist.start ?? '—'} → ${hist.end ?? '—'} (${hist.statusName ?? ''})`}
                                            style={bounds(hist)}
                                            className="pointer-events-none absolute top-0.5 h-1 rounded bg-amber-500"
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
                                {!bar && editable && !linking && (
                                    <button
                                        type="button"
                                        aria-label={`${t('planning.setDates')} · ${row.key}`}
                                        style={bounds(clickedDateRange(ghostDay, scale))}
                                        className={`pointer-events-none absolute top-[9px] h-[22px] overflow-visible rounded border border-dashed border-[var(--accent-primary)] bg-[var(--accent-subtle)] px-1.5 text-left text-[11px] whitespace-nowrap text-[var(--accent-fg)] focus-visible:opacity-100 ${
                                            hover?.id === row.id && !range ? 'opacity-100' : 'opacity-0'
                                        }`}
                                        onClick={() => onChange(row.id, clickedDateRange(day(today), scale), 'move')}
                                    >
                                        {t('planning.setDates')}
                                    </button>
                                )}
                                {bar?.rollup && (
                                    <div
                                        title={label}
                                        style={{ left: bar.left, width: bar.width }}
                                        className="absolute top-[15px] h-2.5 rounded-xs border-x-4 border-violet-600 bg-violet-600/35"
                                    />
                                )}
                                {bar && !bar.rollup && (
                                    <div
                                        className={`group/bar absolute top-[9px] z-[2] flex h-[22px] rounded transition-[filter] hover:brightness-110 ${color} ${row.isInactive ? 'opacity-45 line-through ring-1 ring-dashed ring-slate-400' : ''} ${row.isMilestone ? 'rounded-none' : ''}`}
                                        style={{ left: bar.left, width: bar.width }}
                                        title={label}
                                    >
                                        {row.edit && (
                                            <button
                                                aria-label={`${t('planning.start')} · ${label}`}
                                                aria-disabled={saving}
                                                aria-keyshortcuts="ArrowLeft ArrowRight"
                                                onKeyDown={(e) => adjust(e, row, 'start')}
                                                className="w-1.5 shrink-0 touch-none cursor-ew-resize rounded-l bg-black/25 opacity-0 group-hover/bar:opacity-100 focus-visible:opacity-100"
                                                onPointerDown={(e) => begin(e, row.id, 'start')}
                                            />
                                        )}
                                        <button
                                            aria-label={label}
                                            aria-disabled={!row.edit || saving}
                                            className={`min-w-0 flex-1 truncate px-1 text-left text-[11px] font-medium text-white ${row.edit ? 'touch-none cursor-grab' : ''}`}
                                            aria-keyshortcuts={row.edit ? 'ArrowLeft ArrowRight' : undefined}
                                            onKeyDown={(e) => adjust(e, row, 'move')}
                                            onPointerDown={(e) => row.edit && begin(e, row.id, 'move')}
                                        >
                                            {bar.width > 180 ? `${row.key} ${row.summary}` : bar.width > 80 && row.key}
                                        </button>
                                        {row.edit && (
                                            <button
                                                aria-label={`${t('planning.end')} · ${label}`}
                                                aria-disabled={saving}
                                                aria-keyshortcuts="ArrowLeft ArrowRight"
                                                onKeyDown={(e) => adjust(e, row, 'end')}
                                                className="w-1.5 shrink-0 touch-none cursor-ew-resize rounded-r bg-black/25 opacity-0 group-hover/bar:opacity-100 focus-visible:opacity-100"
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
                                                className="absolute top-1 -right-4 size-3.5 touch-none cursor-crosshair rounded-full border-2 border-blue-600 bg-white opacity-0 group-hover/row:opacity-100 focus-visible:opacity-100 aria-pressed:opacity-100 [@media(hover:none)]:opacity-100"
                                            />
                                        )}
                                    </div>
                                )}
                                {bar && drag?.id === row.id && (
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
                <div
                    aria-hidden="true"
                    style={{ width: frozen }}
                    className="sticky left-0 z-10 min-h-4 flex-1 border-r border-[var(--border-default)] bg-[var(--bg-canvas)]"
                />
            </div>
        </div>
    );
}
