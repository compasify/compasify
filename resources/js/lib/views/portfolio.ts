import type { Dependency, PlanningTask, ScheduleResult } from './scheduling';

const defaultDaysOff: string[] = [];

export function timelineDaysOff(isPortfolio: boolean, personalDaysOff?: string[]) {
    // The same plan can be opened from any source project; personal preferences aren't its calendar.
    return isPortfolio ? defaultDaysOff : (personalDaysOff ?? defaultDaysOff);
}

export function portfolioInsights(
    visible: PlanningTask[],
    dependencies: Dependency[],
    schedule: ScheduleResult | undefined,
    scheduleIds: ReadonlyMap<number, number>,
) {
    const visibleById = new Map(visible.map((issue) => [issue.id, issue]));
    const crossProject = dependencies.flatMap((edge) => {
        const from = visibleById.get(edge.from);
        const to = visibleById.get(edge.to);
        return from && to && from.project !== to.project ? [{ edge, from, to }] : [];
    });
    const critical = visible.flatMap((issue) => {
        const uid = scheduleIds.get(issue.id);
        const outcome = uid === undefined ? undefined : schedule?.tasks[uid];
        return outcome?.critical ? [{ issue, outcome }] : [];
    });
    critical.sort((a, b) => a.outcome.start.localeCompare(b.outcome.start) || a.issue.key.localeCompare(b.issue.key));
    return { crossProject, critical };
}
