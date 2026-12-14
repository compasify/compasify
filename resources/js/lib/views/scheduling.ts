export interface TaskDates {
    start: string | null;
    end: string | null;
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
    team: number | null;
    teamName: string | null;
    releases: number[];
    priority: number;
    minutes: number | null;
    points: number | null;
    sprint: number | null;
    done: boolean;
    edit: boolean;
    link: boolean;
}
export interface Dependency {
    id: number;
    from: number;
    to: number;
    kind?: 'blocks' | 'precedes';
    delayDays?: number;
    lag?: Record<string, unknown>;
}

export function delayLabel(days = 0) {
    return days ? `${days > 0 ? '+' : ''}${days}d` : '';
}
export interface PlanningData {
    today: string;
    tasks: PlanningTask[];
    links: Dependency[];
    engine: Record<'task' | 'assignment' | 'resource' | 'link', Record<string, unknown>> & {
        project: Record<string, unknown> & { info: Record<string, unknown> & { name: string } };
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
    chain: {
        uid: number;
        start: string;
        driver: { kind: 'project_start' | 'summary_gate' | 'link' | 'manual' | 'rollup' | 'constraint' | 'actual' };
    }[];
    late: { total_slack: number };
}

export const day = (date: string) => Date.parse(date.slice(0, 10) + 'T00:00:00Z') / 86400000;
export const iso = (value: number) => new Date(value * 86400000).toISOString().slice(0, 10);
export const weekday = (value: number) => (((value + 3) % 7) + 7) % 7 < 5;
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

// Use local sequential UIDs: database IDs are wider than the engine's u32 keys.
export function projectDocument(
    data: PlanningData & { name?: string },
    rows: OutlineTask[],
    allocate?: (t: PlanningTask, days: number) => Allocation | null,
    daysOff?: string[],
) {
    const { engine, today, links } = data;
    const uid = new Map(rows.map((t, i) => [t.id, i + 1]));
    // Keep every edge in Gantt and issue details. The scheduling engine needs one
    // finish-to-start constraint per pair: the largest signed lag dominates.
    const predecessors = new Map<number, Map<number, Dependency>>();
    for (const edge of links) {
        const source = uid.get(edge.from);
        if (!source || !uid.has(edge.to)) continue;
        const incoming = predecessors.get(edge.to) ?? new Map<number, Dependency>();
        const previous = incoming.get(source);
        if (!previous || (edge.delayDays ?? 0) > (previous.delayDays ?? 0)) incoming.set(source, edge);
        predecessors.set(edge.to, incoming);
    }
    const resources = new Map<string, { uid: number; name: string; max_units: number }>();
    const assignments: Record<string, unknown>[] = [];
    let anchor = '';
    const tasks = rows.map((t, i) => {
        const date = t.start ?? t.end;
        if (date && (!anchor || date < anchor)) anchor = date;
        const days = Math.max(1, workdays(day(date ?? today), day(t.end ?? date ?? today), daysOff));
        const allocation = allocate?.(t, days);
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
                work: Math.round((days * 480 * units) / 10) / 1000,
            });
        }
        return {
            ...engine.task,
            uid: i + 1,
            name: t.summary.trim() ? `${t.key} · ${t.summary}` : t.key,
            outline_level: t.depth + 1,
            priority: Math.max(1, Math.min(999, 999 - t.priority)),
            duration: { minutes: days * 480, unit: 'day', basis: 'working', estimated: !t.end },
            constraint: date ? { type: 'start_no_earlier_than', date: `${date}T08:00` } : engine.task.constraint,
            predecessors: [...(predecessors.get(t.id) ?? [])].map(([predecessor, edge]) => ({
                ...engine.link,
                predecessor,
                ...(edge.lag && { lag: edge.lag }),
            })),
        };
    });
    return JSON.stringify({
        ...engine.project,
        info: { ...engine.project.info, name: data.name ?? engine.project.info.name },
        anchor: { from_start: `${anchor || today}T08:00` },
        tasks,
        resources: [...resources.values()],
        assignments,
    });
}
