import type {
    DependencyKind,
    DurationUnit,
    LagUnit,
    PercentCompleteMode,
    ScheduleConstraintType,
    ScheduleTaskType,
    SchedulingMode,
    TimeBasis,
} from '@/types/issue';

export interface TaskDates {
    start: string | null;
    end: string | null;
}
export interface BaselineRow extends TaskDates {
    slot: number;
    id: number;
    name?: string | null;
    durationMinutes?: number | null;
    workMinutes?: number | null;
    costCents?: number | null;
}
export interface JournalSnapshotRow extends TaskDates {
    id: number;
    existed: boolean;
    statusId?: number | null;
    statusName?: string | null;
}
export interface CalendarHoliday {
    date: string;
    name: string;
}
export type AutoShiftMode = 'strict' | 'shift_on_overlap' | 'manual_warning';
export interface ProjectSchedulingConfigDto {
    autoShiftMode: AutoShiftMode;
    workingDays: number[];
    hoursPerDay: number;
    holidays: CalendarHoliday[];
    advancedControlsEnabled: boolean;
}
export interface RecentCommitBatchDto {
    id: number;
    sourceKind: 'what_if' | 'level_resources' | 'auto_shift';
    undoToken: string;
    summary: string | null;
    createdAt: string;
}
export interface ScheduleImportRunDto {
    id: number;
    sourceFormat: string;
    filename: string;
    status: string;
    report: Record<string, unknown>;
    createdAt: string;
}
export interface PlanningTask extends TaskDates {
    id: number;
    rank: string;
    key: string;
    project: number;
    summary: string;
    epic: boolean;
    parent: number | null;
    member: number | null;
    memberName?: string | null;
    team: number | null;
    teamName: string | null;
    releases: number[];
    priority: number;
    minutes: number | null;
    originalMinutes?: number | null;
    timeSpentMinutes?: number;
    points: number | null;
    sprint: number | null;
    statusName?: string;
    done: boolean;
    edit: boolean;
    link: boolean;
    schedulingMode?: SchedulingMode;
    constraintType?: ScheduleConstraintType;
    constraintDate?: string | null;
    deadlineDate?: string | null;
    taskType?: ScheduleTaskType;
    effortDriven?: boolean;
    isInactive?: boolean;
    percentCompleteMode?: PercentCompleteMode;
    manualPercentComplete?: number | null;
    durationMinutes?: number | null;
    durationUnit?: DurationUnit;
    durationBasis?: TimeBasis;
    isMilestone?: boolean;
    levelingDelayMinutes?: number;
}
export interface Dependency {
    id: number;
    from: number;
    to: number;
    kind?: 'blocks' | 'precedes';
    dependencyType?: DependencyKind;
    engineKind?: 'finish_to_start' | 'start_to_start' | 'finish_to_finish' | 'start_to_finish';
    delayDays?: number;
    lagValue?: number;
    lagUnit?: LagUnit;
    lagBasis?: TimeBasis;
    lag?: Record<string, unknown>;
}

export function delayLabel(days = 0) {
    return days ? `${days > 0 ? '+' : ''}${days}d` : '';
}

export function formatLagValue(value = 0, unit: LagUnit = 'day', basis: TimeBasis = 'working') {
    if (!value) return '';
    const sign = value > 0 ? '+' : '';
    const prefix = basis === 'elapsed' && unit !== 'percent' ? 'e' : '';
    const suffix =
        unit === 'minute' ? 'm' : unit === 'hour' ? 'h' : unit === 'week' ? 'w' : unit === 'percent' ? '%' : 'd';
    return `${sign}${value}${prefix}${suffix}`;
}

export function formatDependencyLabel(edge: {
    dependencyType?: DependencyKind;
    dependency_type?: DependencyKind;
    lagValue?: number;
    lag_value?: number;
    lagUnit?: LagUnit;
    lag_unit?: LagUnit;
    lagBasis?: TimeBasis;
    lag_basis?: TimeBasis;
    delayDays?: number;
    delay_days?: number;
}) {
    const dep = (edge.dependencyType ?? edge.dependency_type ?? 'fs').toUpperCase();
    const val = edge.lagValue ?? edge.lag_value ?? edge.delayDays ?? edge.delay_days ?? 0;
    const unit = edge.lagUnit ?? edge.lag_unit ?? 'day';
    const basis = edge.lagBasis ?? edge.lag_basis ?? 'working';
    const lagText = formatLagValue(val, unit, basis);
    if (dep === 'FS') return lagText;
    return lagText ? `${dep} ${lagText}` : dep;
}

export interface PlanningData {
    today: string;
    tasks: PlanningTask[];
    links: Dependency[];
    schedulingConfig?: ProjectSchedulingConfigDto;
    recentCommits?: RecentCommitBatchDto[];
    importRuns?: ScheduleImportRunDto[];
    engine: Record<'task' | 'assignment' | 'resource' | 'link', Record<string, unknown>> & {
        project: Record<string, unknown> & {
            info: Record<string, unknown> & { name: string };
            calendars?: Record<string, unknown>[];
        };
    };
}
export interface OutlineTask extends PlanningTask {
    depth: number;
}
export interface Outcome {
    start: string;
    finish: string;
    critical: boolean;
}
export interface ScheduleResult {
    tasks: Record<number, Outcome>;
}
export interface Preview {
    schedule: ScheduleResult;
    changes: { task: number; before?: Outcome; after?: Outcome }[];
    reasons: { task: number; priority: number; blocked_by: number; not_before: string; resource: number }[];
    unresolved: number[];
}
export interface Explanation {
    date: string;
    steps?: { kind?: string; [key: string]: unknown }[];
    chain: {
        uid: number;
        start: string;
        driver: { kind: 'project_start' | 'summary_gate' | 'link' | 'manual' | 'rollup' | 'constraint' | 'actual' };
    }[];
    late: { total_slack: number; free_slack?: number; critical?: boolean };
}

export const day = (date: string) => Date.parse(date.slice(0, 10) + 'T00:00:00Z') / 86400000;
export const iso = (value: number) => new Date(value * 86400000).toISOString().slice(0, 10);
export const weekday = (value: number) => (((value + 3) % 7) + 7) % 7 < 5;

export function dateVarianceDays(
    actual: string | null | undefined,
    baseline: string | null | undefined,
): number | null {
    if (!actual || !baseline) return null;
    return Math.round(day(actual) - day(baseline));
}

export function workdays(first: number, last: number, daysOff?: Iterable<string>) {
    const length = Math.max(0, last - first + 1);
    let count = Math.floor(length / 7) * 5;
    for (let i = 0; i < length % 7; i++) if (weekday(first + i)) count++;
    if (daysOff) {
        const seen = new Set<number>();
        for (const off of daysOff) {
            const d = day(off);
            if (d >= first && d <= last && weekday(d) && !seen.has(d)) {
                seen.add(d);
                count = Math.max(0, count - 1);
            }
        }
    }
    return count;
}

export function outline(tasks: PlanningTask[]): OutlineTask[] {
    const children = new Map<number, PlanningTask[]>();
    const ids = new Set(tasks.map((t) => t.id));
    const seen = new Set<number>();
    const rows: OutlineTask[] = [];
    for (const t of tasks) {
        const parent = t.parent && ids.has(t.parent) ? t.parent : 0;
        if (!children.has(parent)) children.set(parent, []);
        children.get(parent)?.push(t);
    }
    function append(t: PlanningTask, depth: number) {
        if (seen.has(t.id)) return;
        seen.add(t.id);
        rows.push({ ...t, depth });
        for (const child of children.get(t.id) ?? []) append(child, depth + 1);
    }
    for (const root of children.get(0) ?? []) append(root, 0);
    for (const t of tasks) append(t, 0);
    return rows;
}

export type DateAction = 'start' | 'end' | 'move';

export function draggedDateRange(start: number, end: number, distance: number): TaskDates | null {
    if (start === end || distance < 6) return null;
    return { start: iso(Math.min(start, end)), end: iso(Math.max(start, end)) };
}

const CLICK_DAYS = { day: 3, week: 7, month: 14, quarter: 30 };

/** The dates an undated task gets from one click, long enough to grab at that scale. */
export function clickedDateRange(first: number, scale: keyof typeof CLICK_DAYS): TaskDates {
    return { start: iso(first), end: iso(first + CLICK_DAYS[scale] - 1) };
}

/** The span of each undated row's descendants, for rows in outline order. */
export function rollupDates(rows: (TaskDates & { id: number; depth: number })[]): Map<number, TaskDates> {
    const spans = new Map<number, TaskDates>();
    const open: { id: number; depth: number; dated: boolean }[] = [];
    for (const row of rows) {
        while (open.length && open[open.length - 1].depth >= row.depth) open.pop();
        const start = row.start ?? row.end;
        const end = row.end ?? row.start;
        if (start && end) {
            for (const parent of open) {
                if (parent.dated) continue;
                const span = spans.get(parent.id);
                spans.set(parent.id, {
                    start: span?.start && span.start < start ? span.start : start,
                    end: span?.end && span.end > end ? span.end : end,
                });
            }
        }
        open.push({ id: row.id, depth: row.depth, dated: !!start });
    }
    return spans;
}

export function moveDates(t: TaskDates, delta: number, handle: DateAction, today: string) {
    const first = day(t.start ?? t.end ?? today);
    const last = Math.max(first, day(t.end ?? t.start ?? today));
    return {
        start: handle === 'end' ? t.start : iso(handle === 'move' ? first + delta : Math.min(last, first + delta)),
        end: handle === 'start' ? t.end : iso(handle === 'move' ? last + delta : Math.max(first, last + delta)),
    };
}

export function dateChanges(task: TaskDates, dates: TaskDates, action: DateAction) {
    return {
        ...((action === 'move' || (action === 'start' && dates.start !== task.start)) && {
            start_date: dates.start,
            expected_start_date: task.start,
        }),
        ...((action === 'move' || (action === 'end' && dates.end !== task.end)) && {
            due_date: dates.end,
            expected_due_date: task.end,
        }),
    };
}

// Only remove edges inside strongly connected components from the preview.
// Keep incoming/outgoing dependencies and the original links for repair and export.
export function previewLinks(links: Dependency[]) {
    const forward = new Map<number, number[]>();
    const reverse = new Map<number, number[]>();
    for (const { from, to } of links) {
        if (!forward.has(from)) forward.set(from, []);
        if (!reverse.has(to)) reverse.set(to, []);
        forward.get(from)!.push(to);
        reverse.get(to)!.push(from);
    }
    const visited = new Set<number>();
    const order: number[] = [];
    for (const root of forward.keys()) {
        if (visited.has(root)) continue;
        const stack = [{ id: root, next: 0 }];
        visited.add(root);
        while (stack.length) {
            const frame = stack[stack.length - 1];
            const child = forward.get(frame.id)?.[frame.next++];
            if (child === undefined) {
                order.push(frame.id);
                stack.pop();
            } else if (!visited.has(child)) {
                visited.add(child);
                stack.push({ id: child, next: 0 });
            }
        }
    }
    const component = new Map<number, number>();
    for (const root of order.reverse()) {
        if (component.has(root)) continue;
        const stack = [root];
        while (stack.length) {
            const id = stack.pop()!;
            if (component.has(id)) continue;
            component.set(id, root);
            for (const parent of reverse.get(id) ?? []) stack.push(parent);
        }
    }
    const ignored = new Set(links.filter((e) => component.get(e.from) === component.get(e.to)));
    return { ignored, active: ignored.size ? links.filter((e) => !ignored.has(e)) : links };
}

export interface Allocation {
    resource: string;
    units: number;
    maximum: number;
}

function mapEngineLinkKind(edge: Dependency): string {
    if (edge.engineKind) return edge.engineKind;
    switch (edge.dependencyType) {
        case 'ss':
            return 'start_to_start';
        case 'ff':
            return 'finish_to_finish';
        case 'sf':
            return 'start_to_finish';
        default:
            return 'finish_to_start';
    }
}

function mapEngineConstraint(t: PlanningTask, fallbackDate: string | null, defaultConstraint: unknown) {
    const kind = t.constraintType ?? 'asap';
    const cDate = t.constraintDate ?? fallbackDate;
    switch (kind) {
        case 'alap':
            return { type: 'as_late_as_possible' };
        case 'mso':
            return cDate ? { type: 'must_start_on', date: `${cDate}T08:00` } : defaultConstraint;
        case 'mfo':
            return cDate ? { type: 'must_finish_on', date: `${cDate}T17:00` } : defaultConstraint;
        case 'snet':
            return cDate ? { type: 'start_no_earlier_than', date: `${cDate}T08:00` } : defaultConstraint;
        case 'snlt':
            return cDate ? { type: 'start_no_later_than', date: `${cDate}T08:00` } : defaultConstraint;
        case 'fnet':
            return cDate ? { type: 'finish_no_earlier_than', date: `${cDate}T17:00` } : defaultConstraint;
        case 'fnlt':
            return cDate ? { type: 'finish_no_later_than', date: `${cDate}T17:00` } : defaultConstraint;
        default:
            return fallbackDate ? { type: 'start_no_earlier_than', date: `${fallbackDate}T08:00` } : defaultConstraint;
    }
}

// Use local sequential UIDs: database IDs are wider than the engine's u32 keys.
// Inactive tasks are excluded from CPM calculation because plannercraft_core V1
// stores `active` without excluding inactive rows from scheduling.
export function projectDocument(
    data: PlanningData & { name?: string },
    rows: OutlineTask[],
    allocate?: (t: PlanningTask, days: number) => Allocation | null,
    daysOff?: string[],
) {
    const { engine, today, links, schedulingConfig } = data;
    const activeRows = rows.filter((r) => !r.isInactive);
    const uid = new Map(activeRows.map((t, i) => [t.id, i + 1]));
    const minutesPerDay = Math.max(60, Math.min(1440, (schedulingConfig?.hoursPerDay ?? 8) * 60));

    const combinedHolidays = new Map<string, string>();
    for (const d of daysOff ?? []) combinedHolidays.set(d, 'Day off');
    for (const h of schedulingConfig?.holidays ?? []) combinedHolidays.set(h.date, h.name || 'Holiday');
    const allOffDates = [...combinedHolidays.keys()];

    // Preserve distinct dependency kinds per (source, target) pair.
    const predecessors = new Map<number, Map<string, { predecessor: number; edge: Dependency }>>();
    for (const edge of links) {
        const source = uid.get(edge.from);
        if (!source || !uid.has(edge.to)) continue;
        const incoming = predecessors.get(edge.to) ?? new Map<string, { predecessor: number; edge: Dependency }>();
        const linkKind = mapEngineLinkKind(edge);
        const dedupKey = `${source}:${linkKind}`;
        const previous = incoming.get(dedupKey);
        const edgeLag = edge.lagValue ?? edge.delayDays ?? 0;
        const prevLag = previous ? (previous.edge.lagValue ?? previous.edge.delayDays ?? 0) : -Infinity;
        if (!previous || edgeLag > prevLag) incoming.set(dedupKey, { predecessor: source, edge });
        predecessors.set(edge.to, incoming);
    }

    const resources = new Map<string, { uid: number; name: string; max_units: number }>();
    const assignments: Record<string, unknown>[] = [];
    let anchor = '';
    const tasks = activeRows.map((t, i) => {
        const date = t.start ?? t.end;
        if (date && (!anchor || date < anchor)) anchor = date;
        const days = t.isMilestone
            ? 0
            : Math.max(1, workdays(day(date ?? today), day(t.end ?? date ?? today), allOffDates));
        const durationMins = t.isMilestone ? 0 : t.durationMinutes != null ? t.durationMinutes : days * minutesPerDay;
        const allocation = allocate?.(t, Math.max(1, days));
        if (allocation) {
            const { resource, units, maximum } = allocation;
            if (!resources.has(resource))
                resources.set(resource, {
                    ...engine.resource,
                    uid: resources.size + 1,
                    name: resource,
                    max_units: maximum,
                });
            assignments.push({
                ...engine.assignment,
                uid: i + 1,
                task: i + 1,
                resource: resources.get(resource)?.uid,
                units,
                work: Math.round((Math.max(1, days) * minutesPerDay * units) / 10) / 1000,
            });
        }
        const mode =
            t.schedulingMode === 'manual'
                ? {
                      manual: {
                          start: t.start ? `${t.start}T08:00` : null,
                          finish: t.end ? `${t.end}T17:00` : null,
                          duration: null,
                      },
                  }
                : 'auto';
        return {
            ...engine.task,
            uid: i + 1,
            name: t.summary.trim() ? `${t.key} · ${t.summary}` : t.key,
            outline_level: t.depth + 1,
            priority: Math.max(1, Math.min(999, 999 - t.priority)),
            task_type: t.taskType ?? 'fixed_units',
            effort_driven: Boolean(t.effortDriven),
            milestone: Boolean(t.isMilestone),
            mode,
            duration: {
                minutes: durationMins,
                unit: t.durationUnit ?? 'day',
                basis: t.durationBasis ?? 'working',
                estimated: !t.end && t.durationMinutes == null,
            },
            constraint: mapEngineConstraint(t, date, engine.task.constraint),
            ...(t.deadlineDate ? { deadline: `${t.deadlineDate}T17:00` } : {}),
            ...(t.levelingDelayMinutes && t.levelingDelayMinutes > 0
                ? {
                      leveling_delay: {
                          minutes: t.levelingDelayMinutes,
                          unit: 'minute',
                          basis: 'working',
                      },
                  }
                : {}),
            predecessors: [...(predecessors.get(t.id)?.values() ?? [])].map(({ predecessor, edge }) => ({
                ...engine.link,
                predecessor,
                kind: mapEngineLinkKind(edge),
                ...(edge.lag && { lag: edge.lag }),
            })),
        };
    });

    const baseCalendars = Array.isArray(engine.project.calendars) ? engine.project.calendars : [];
    const calendars = baseCalendars.map((cal, idx) => {
        if (idx !== 0 || combinedHolidays.size === 0) return cal;
        const existingExceptions = Array.isArray((cal as { exceptions?: unknown[] }).exceptions)
            ? (cal as { exceptions: unknown[] }).exceptions
            : [];
        const injected = [...combinedHolidays.entries()].slice(0, 500).map(([dateStr, name]) => ({
            name,
            period: { from: dateStr, to: dateStr },
            setting: 'non_working',
            recurrence: 'none',
            occurrences: null,
        }));
        return {
            ...cal,
            exceptions: [...existingExceptions, ...injected],
        };
    });

    return JSON.stringify({
        ...engine.project,
        info: { ...engine.project.info, name: data.name ?? engine.project.info.name },
        anchor: { from_start: `${anchor || today}T08:00` },
        ...(calendars.length > 0 ? { calendars } : {}),
        tasks,
        resources: [...resources.values()],
        assignments,
    });
}
