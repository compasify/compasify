import { Link } from '@inertiajs/react';
import { useState, type KeyboardEvent, type PointerEvent } from 'react';
import { useTranslation } from '@/i18n';
import {
    day,
    iso,
    moveDates,
    type DateAction,
    type Dependency,
    type OutlineTask,
    type TaskDates,
} from '@/lib/views/scheduling';

const scales = { day: 40, week: 16, month: 6, quarter: 2 };
export type Scale = keyof typeof scales;
interface Props {
    rows: OutlineTask[];
    today: string;
    scale: Scale;
    links: Dependency[];
    critical: Set<number>;
    baseline: Map<number, TaskDates>;
    canExplain: boolean;
    saving: boolean;
    explaining?: number;
    onChange: (id: number, dates: TaskDates, action: DateAction) => void;
    onLink: (from: number, to: number) => void;
    onExplain: (id: number) => void;
}
type Drag = { id: number; action: DateAction | 'link'; x: number; delta: number; y: number };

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
    rows,
    today,
    scale,
    links,
    critical,
    baseline,
    canExplain,
    saving,
    explaining,
    onChange,
    onLink,
    onExplain,
}: Props) {
    const { t, locale } = useTranslation();
    const [drag, setDrag] = useState<Drag | null>(null);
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
    if (rows.some((r) => !r.start && !r.end) || !dates.length) dates.push(day(today));
    const start = Math.min(...dates) - Math.ceil(42 / px);
    const end = Math.max(...dates) + Math.ceil(180 / px);
    const width = Math.max(760, (end - start + 1) * px);
    const axis = ticks(start, start + Math.ceil(width / px), scale, locale);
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
        } else if (drag.delta) onChange(task.id, moveDates(task, drag.delta, drag.action, today), drag.action);
    }
    return (
        <div
            onKeyDown={(e) => {
                if (e.key === 'Escape') setSource(undefined);
            }}
            className="max-h-[65vh] overflow-auto rounded-md border border-[var(--border-default)] text-xs select-none"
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
            <div style={{ width: width + 260 }} className="relative">
                <div className="sticky top-0 z-20 flex h-10 items-center border-b bg-[var(--bg-subtle)]">
                    <div
                        role="status"
                        className="sticky left-0 z-10 flex h-full w-[260px] items-center border-r bg-[var(--bg-subtle)] px-3 font-medium"
                    >
                        {linking
                            ? t('planning.chooseTarget', { key: linking.key })
                            : `${t('projects.views.issues')} · ${rows.length}`}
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
                    className="pointer-events-none absolute inset-y-10 bottom-0 left-[260px] overflow-hidden"
                    style={{ width }}
                >
                    {axis.map((mark) => (
                        <div
                            key={mark.x}
                            style={{ left: (mark.x - start) * px }}
                            className="absolute inset-y-0 border-l border-[var(--border-default)] opacity-60"
                        />
                    ))}
                    <div
                        className="absolute inset-y-0 border-l border-blue-500"
                        style={{ left: (day(today) - start) * px }}
                    />
                    <svg width={width} height={rows.length * 44} aria-hidden="true">
                        <defs>
                            <marker id="arrow" markerWidth="7" markerHeight="7" refX="6" refY="3" orient="auto">
                                <path d="M0 0L6 3L0 6Z" fill="currentColor" />
                            </marker>
                        </defs>
                        {links.map((edge) => {
                            const a = bars.get(edge.from),
                                b = bars.get(edge.to);
                            if (!a || !b) return null;
                            const x = a.left + a.width,
                                mid = a.y + (a.y < b.y ? 21 : -21);
                            return (
                                <path
                                    key={edge.id}
                                    d={`M${x} ${a.y}h12V${mid}H${b.left - 12}V${b.y}H${b.left}`}
                                    markerEnd="url(#arrow)"
                                    fill="none"
                                    stroke="currentColor"
                                    opacity="0.55"
                                />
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
                    const color = critical.has(row.id) ? 'bg-red-600' : row.epic ? 'bg-violet-600' : 'bg-blue-600';
                    return (
                        <div
                            key={row.id}
                            data-task={row.id}
                            className="flex h-11 border-b border-[var(--border-default)] hover:bg-sky-500/5"
                        >
                            <div
                                className="sticky left-0 z-10 flex w-[260px] items-center border-r bg-[var(--bg-canvas)] pr-2"
                                style={{ paddingLeft: 10 + row.depth * 13 }}
                            >
                                <Link
                                    title={row.summary}
                                    href={`/browse/${row.key}`}
                                    className={`truncate hover:underline ${row.epic ? 'font-bold' : ''}`}
                                >
                                    {row.key} · {row.summary}
                                </Link>
                                <button
                                    type="button"
                                    className="ml-auto shrink-0 px-1 underline disabled:opacity-50"
                                    aria-label={`${action} · ${label}`}
                                    disabled={!linking && (!canExplain || explaining === row.id)}
                                    onClick={() => {
                                        if (!linking) return onExplain(row.id);
                                        setSource(undefined);
                                        if (linking.id !== row.id) onLink(linking.id, row.id);
                                    }}
                                >
                                    {action}
                                </button>
                            </div>
                            <div className="relative flex-1">
                                {snapshot && (snapshot.start || snapshot.end) && (
                                    <div
                                        title={`${t('planning.baseline')}: ${snapshot.start ?? '—'} → ${snapshot.end ?? '—'}`}
                                        style={bounds(snapshot)}
                                        className="absolute bottom-1 h-1.5 rounded bg-slate-400"
                                    />
                                )}
                                <div
                                    className={`absolute top-2.5 flex h-[22px] rounded ${color} ${!bar.dates.start && !bar.dates.end ? 'opacity-40' : ''}`}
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
