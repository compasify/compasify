import { day, iso, weekday, workdays, type PlanningData, type PlanningTask } from './scheduling';

export interface Rate {
    resource: string;
    from: string;
    minutes: number;
    points: number;
    cents: number | null;
}
export interface CapacityData extends PlanningData {
    admin: boolean;
    rates: Rate[];
    resources: Record<string, string>;
    sprints: { id: number; name: string; start: string | null; end: string | null }[];
}
export type Group = 'member' | 'team';
export type Unit = 'minutes' | 'points';
export interface Period {
    start: string;
    end: string;
    sprint: number | null;
}

export function effectiveRate(rates: Rate[], resource: string, date: string) {
    return rates.findLast((rate) => rate.resource === resource && rate.from <= date);
}

export function isOverloaded(load: number, capacity: number | null) {
    return capacity !== null && load - capacity > 1e-9;
}

export function workloadItems(tasks: PlanningTask[], group: Group, resource: string, unit: Unit, date: string) {
    if (!weekday(day(date))) return [];
    return tasks.flatMap((task) => {
        if (`${group}:${task[group]}` !== resource || !task.start || !task.end) return [];
        if (date < task.start || date > task.end) return [];
        const amount = task[unit] ?? 0;
        const days = workdays(day(task.start), day(task.end));
        return amount > 0 && days > 0 ? [{ task, amount: amount / days }] : [];
    });
}

export function workload(data: CapacityData, group: Group, period: Period, unit: Unit) {
    const first = day(period.start),
        last = day(period.end);
    const days: number[] = [];
    if (!Number.isFinite(first + last) || first > last || last - first > 365) return null;
    for (let d = first; d <= last; d++) if (weekday(d)) days.push(d);
    const tasks: PlanningTask[] = [];
    let missing = 0;
    const rows = Object.entries(data.resources)
        .filter(([id]) => id.startsWith(`${group}:`))
        .map(([id, name]) => {
            const cells = days.map((d) => {
                const rate = effectiveRate(data.rates, id, iso(d));
                return { date: iso(d), capacity: rate?.[unit] ?? null, load: 0, cents: rate?.cents ?? null };
            });
            return { id, name, cells };
        });
    const byId = new Map(rows.map((r) => [r.id, r]));
    const summaries = new Set(data.tasks.map((task) => task.parent));
    for (const task of data.tasks) {
        if (task.done || summaries.has(task.id) || (period.sprint && task.sprint !== period.sprint)) continue;
        const start = task.start ?? task.end,
            end = task.end ?? task.start;
        if (!period.sprint && start && end && (end < period.start || start > period.end)) continue;
        const row = byId.get(`${group}:${task[group]}`);
        const amount = task[unit];
        if (!row || amount == null || (!period.sprint && !start)) {
            missing++;
            continue;
        }
        const from = start ? day(start) : first,
            to = end ? day(end) : last;
        const count = workdays(from, to);
        const overlap = workdays(Math.max(first, from), Math.min(last, to));
        if (!overlap && !period.sprint) {
            missing++;
            continue;
        }
        const spread = period.sprint ? overlap || days.length : count;
        if (!spread) {
            missing++;
            continue;
        }
        for (const [i, d] of days.entries()) {
            if (!overlap || (d >= from && d <= to)) row.cells[i].load += amount / spread;
        }
        tasks.push({
            ...task,
            start: iso(overlap ? Math.max(first, from) : first),
            end: iso(overlap ? Math.min(last, to) : last),
            [unit]: period.sprint ? amount : (amount * overlap) / count,
        });
    }
    return {
        days,
        tasks,
        missing,
        rows: rows.map((row) => {
            const overloadedDays = row.cells.filter((cell) => isOverloaded(cell.load, cell.capacity)).length;
            const unknownDays = row.cells.filter((cell) => cell.load > 0 && cell.capacity === null).length;
            const capacity = row.cells.some((c) => c.capacity === null)
                ? null
                : row.cells.reduce((sum, c) => sum + (c.capacity ?? 0), 0);
            const load = row.cells.reduce((sum, c) => sum + c.load, 0);
            const cost =
                unit === 'minutes' && row.cells.every((c) => !c.load || c.cents != null)
                    ? Math.round(row.cells.reduce((sum, c) => sum + (c.load * (c.cents ?? 0)) / 60, 0))
                    : null;
            return {
                ...row,
                capacity,
                load,
                cost,
                overloadedDays: unknownDays && !overloadedDays ? null : overloadedDays,
                unknownDays,
            };
        }),
    };
}
