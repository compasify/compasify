import { describe, expect, it } from 'vite-plus/test';
import { sortTimeline } from '@/components/planning/TimelineSort';
import { isOverloaded, workload, workloadItems, type CapacityData } from '../capacity';
import { portfolioInsights, timelineDaysOff } from '../portfolio';
import {
    dateChanges,
    day,
    delayLabel,
    draggedDateRange,
    moveDates,
    outline,
    previewLinks,
    projectDocument,
    workdays,
    type PlanningTask,
} from '../scheduling';

const task: PlanningTask = {
    id: 7000000000,
    rank: '0|hzzzzz:',
    project: 3,
    key: 'OPS-1',
    summary: 'Prepare release',
    epic: false,
    parent: null,
    member: 5,
    team: 9,
    teamName: 'Ops',
    releases: [],
    priority: 2,
    minutes: 720,
    points: 6,
    sprint: 3,
    done: false,
    edit: true,
    link: true,
    start: '2026-03-06',
    end: '2026-03-10',
};
const data: CapacityData = {
    tasks: [task],
    links: [],
    admin: true,
    today: '2026-03-06',
    sprints: [],
    resources: { 'member:5': 'Rey', 'team:9': 'Ops' },
    rates: [
        { resource: 'member:5', from: '2026-03-01', minutes: 480, points: 3, cents: 2000 },
        { resource: 'member:5', from: '2026-03-09', minutes: 120, points: 1, cents: 2500 },
    ],
    engine: {
        task: {},
        resource: {},
        assignment: {},
        link: { kind: 'finish_to_start' },
        project: { info: { name: 'Compasify', title: 'Release schedule' } },
    },
};

describe('planning', () => {
    it('sorts sibling rows by LexoRank in both directions without detaching children', () => {
        const rows = outline([
            { ...task, id: 1, rank: '0|zzz:' },
            { ...task, id: 2, rank: '0|a:' },
            { ...task, id: 3, rank: '0|9:', parent: 1 },
            { ...task, id: 4, rank: '0|a0:' },
        ]);
        expect(sortTimeline(rows, { field: 'rank', descending: false }, new Map()).map(({ id }) => id)).toEqual([
            4, 2, 1, 3,
        ]);
        expect(sortTimeline(rows, { field: 'rank', descending: true }, new Map()).map(({ id }) => id)).toEqual([
            1, 3, 2, 4,
        ]);
    });
    it('promotes an orphaned visible issue instead of attaching it to a preceding unrelated row', () => {
        const rows = outline([
            { ...task, id: 1, summary: 'Zulu' },
            { ...task, id: 2, summary: 'Hidden parent' },
            { ...task, id: 3, parent: 2, summary: 'Alpha' },
            { ...task, id: 4, parent: 3, summary: 'Child' },
        ]).filter((row) => row.id !== 2);

        expect(
            sortTimeline(rows, { field: 'summary', descending: false }, new Map()).map(({ id, depth }) => [id, depth]),
        ).toEqual([
            [3, 0],
            [4, 1],
            [1, 0],
        ]);
        expect(
            sortTimeline(rows, { field: 'rank', descending: false }, new Map()).map(({ id, depth }) => [id, depth]),
        ).toEqual([
            [1, 0],
            [3, 0],
            [4, 1],
        ]);
    });

    it('does not replace issue dates on a click or incidental movement across a day boundary', () => {
        const first = day('2026-03-06');
        expect(draggedDateRange(first, first, 0)).toBeNull();
        expect(draggedDateRange(first, first + 1, 2)).toBeNull();
        expect(draggedDateRange(first + 2, first, 24)).toEqual({ start: '2026-03-06', end: '2026-03-08' });
    });

    it('maps wide IDs to local UIDs after nesting and preserves cross-project links', () => {
        const epic = { ...task, id: 42, epic: true, key: 'OPS-2' };
        const other = { ...task, id: 16, project: 4, key: 'APP-1' };
        const rows = outline([{ ...task, parent: 42 }, epic, other]);
        const document = JSON.parse(
            projectDocument(
                {
                    ...data,
                    name: 'Operations portfolio',
                    tasks: [...rows, { ...task, id: 17, summary: 'Hidden issue' }],
                    links: [
                        { id: 1, from: task.id, to: 16 },
                        { id: 2, from: 17, to: 16 },
                    ],
                },
                rows,
            ),
        );
        expect(document).not.toHaveProperty('name');
        expect(document.info).toEqual({ name: 'Operations portfolio', title: 'Release schedule' });
        expect(document.tasks).toHaveLength(3);
        expect(document.tasks[1]).toMatchObject({
            uid: 2,
            outline_level: 2,
            name: 'OPS-1 · Prepare release',
            duration: { minutes: 1440 },
        });
        expect(document.tasks[2].predecessors).toEqual([{ kind: 'finish_to_start', predecessor: 2 }]);
    });
    it('preserves signed Redmine lag and projects only the strongest parallel scheduling constraint', () => {
        const rows = outline([task, { ...task, id: 42, project: 4 }]);
        const lag = { basis: 'working', value: { kind: 'time', minutes: 960, unit: 'day' } };
        const dependency = { id: 1, from: task.id, to: 42, kind: 'precedes' as const, delayDays: 2, lag };
        const block = { id: 2, from: task.id, to: 42 };
        for (const links of [
            [dependency, block],
            [block, dependency],
        ]) {
            const doc = JSON.parse(projectDocument({ ...data, links }, rows));
            expect(doc.tasks[1].predecessors).toEqual([{ kind: 'finish_to_start', predecessor: 1, lag }]);
            expect(links).toHaveLength(2);
        }
        expect(delayLabel(2)).toBe('+2d');
        expect(delayLabel(-2)).toBe('-2d');
        expect(delayLabel()).toBe('');
    });
    it('drags across a daylight saving boundary and clamps resizing at a single day', () => {
        expect(moveDates(task, 3, 'move', data.today)).toEqual({ start: '2026-03-09', end: '2026-03-13' });
        expect(moveDates(task, -10, 'end', data.today).end).toBe(task.start);
        expect(moveDates(task, 12, 'start', data.today).start).toBe(task.end);
    });
    it('patches only the resized edge even when the opposite date is missing', () => {
        const open = { ...task, end: null };
        expect(dateChanges(open, moveDates(open, -1, 'start', data.today), 'start')).toEqual({
            start_date: '2026-03-05',
            expected_start_date: task.start,
        });
        expect(dateChanges(open, moveDates(open, 1, 'end', data.today), 'end')).toEqual({
            due_date: '2026-03-07',
            expected_due_date: null,
        });
    });
    it('guards both dates when moving a partially scheduled issue', () => {
        const open = { ...task, start: null };
        expect(dateChanges(open, moveDates(open, 1, 'move', data.today), 'move')).toEqual({
            start_date: '2026-03-11',
            due_date: '2026-03-11',
            expected_start_date: null,
            expected_due_date: task.end,
        });
    });
    it('keeps dependencies entering and leaving a legacy cycle and between unrelated tasks', () => {
        const links = [
            [1, 2],
            [2, 3],
            [3, 2],
            [3, 4],
            [5, 6],
            [7, 7],
        ].map(([from, to], id) => ({ id, from, to }));
        const { active, ignored } = previewLinks(links);
        expect(active.map((edge) => edge.id)).toEqual([0, 3, 4]);
        expect([...ignored].map((edge) => edge.id)).toEqual([1, 2, 5]);
    });
    it('counts leaf estimates once and reports work outside the eligible roster', () => {
        const tasks = [task, { ...task, id: 2, parent: task.id }, { ...task, id: 3, member: 99 }];
        const result = workload(
            { ...data, tasks },
            'member',
            { start: '2026-03-06', end: '2026-03-10', sprint: null },
            'minutes',
        );
        expect(result?.rows.map((row) => row.load)).toEqual([720]);
        expect(result?.tasks.map((row) => row.id)).toEqual([2]);
        expect(result?.missing).toBe(1);
    });
    it('prorates a clipped week and applies the correct capacity and cost on each day', () => {
        const result = workload(data, 'member', { start: '2026-03-06', end: '2026-03-09', sprint: null }, 'minutes');
        expect(result?.rows[0]).toMatchObject({ load: 480, capacity: 600, cost: 18000 });
        expect(result?.rows[0].cells[1]).toMatchObject({ load: 240, capacity: 120 });
    });
    it('counts undated sprint estimates once for the assigned team and excludes completed work', () => {
        const tasks = [
            { ...task, start: null, end: null },
            { ...task, id: 9, done: true },
            { ...task, id: 11, sprint: 5 },
        ];
        const result = workload(
            { ...data, tasks },
            'team',
            { start: '2026-03-06', end: '2026-03-10', sprint: 3 },
            'points',
        );
        expect(result?.rows[0]).toMatchObject({ load: 6, capacity: null });
        expect(result?.tasks).toHaveLength(1);
    });
    it('explains a team’s overloaded sprint day with the exact contributing issue loads', () => {
        const load = workload(
            {
                ...data,
                tasks: [
                    { ...task, id: 1, start: null, end: null },
                    { ...task, id: 2, start: '2026-03-09' },
                    { ...task, id: 3, sprint: 99 },
                    { ...task, id: 4, done: true },
                ],
                rates: [{ resource: 'team:9', from: '2026-03-01', minutes: 480, points: 4, cents: null }],
            },
            'team',
            { start: '2026-03-06', end: '2026-03-10', sprint: 3 },
            'points',
        )!;
        const [team] = load.rows;
        expect(team.load).toBe(12);
        expect(team.cells.filter((cell) => isOverloaded(cell.load, cell.capacity)).map((cell) => cell.date)).toEqual([
            '2026-03-09',
            '2026-03-10',
        ]);
        const items = workloadItems(load.tasks, 'team', team.id, 'points', '2026-03-09');
        expect(items.map(({ task, amount }) => [task.id, amount])).toEqual([
            [1, 2],
            [2, 3],
        ]);
        expect(items.reduce((total, { amount }) => total + amount, 0)).toBe(team.cells[1].load);
        expect(isOverloaded(50, null)).toBe(false);
        expect(isOverloaded(0.1 + 0.2, 0.3)).toBe(false);
    });
    it('distinguishes missing capacity on busy days from a confirmed zero or a known overload', () => {
        const period = { start: '2026-03-06', end: '2026-03-11', sprint: null };
        const getRow = (rates: CapacityData['rates']) =>
            workload({ ...data, rates }, 'member', period, 'minutes')?.rows[0];
        const rate = { resource: 'member:5', from: '2026-03-09', minutes: 120, points: 1, cents: null };
        expect(getRow([])).toMatchObject({ overloadedDays: null, unknownDays: 3 });
        expect(getRow([rate])).toMatchObject({ overloadedDays: 2, unknownDays: 1 });
        expect(getRow([{ ...rate, minutes: 480 }])).toMatchObject({ overloadedDays: null, unknownDays: 1 });
        expect(getRow([{ ...rate, from: '2026-03-06', minutes: 480 }])).toMatchObject({
            overloadedDays: 0,
            unknownDays: 0,
        });
    });
    it('builds the same Plan schedule and scenario from projects whose personal days off differ', () => {
        const other = { ...task, id: 42, project: 4 };
        const source = { ...data, name: 'Release plan', links: [{ id: 1, from: task.id, to: other.id }] };
        const base = outline([task, other]);
        const scenario = outline([task, { ...other, end: '2026-03-11' }]);
        const fromFirstProject = ['2026-03-06'];
        const fromSecondProject = ['2026-03-09', '2026-03-10'];
        for (const rows of [base, scenario]) {
            expect(projectDocument(source, rows, undefined, timelineDaysOff(true, fromFirstProject))).toBe(
                projectDocument(source, rows, undefined, timelineDaysOff(true, fromSecondProject)),
            );
            expect(projectDocument(source, rows, undefined, timelineDaysOff(false, fromFirstProject))).not.toBe(
                projectDocument(source, rows, undefined, timelineDaysOff(false, fromSecondProject)),
            );
        }
    });
    it('only reports cross-project dependencies and critical outcomes for visible portfolio rows', () => {
        const first = { ...task, id: 1 };
        const second = { ...task, id: 2, key: 'APP-1', project: 4 };
        const independent = { ...task, id: 3, key: 'APP-2', project: 4 };
        const edges = [
            { id: 1, from: 1, to: 2 },
            { id: 2, from: 2, to: 3 },
            { id: 3, from: 1, to: 4 },
        ];
        const outcome = { start: '2026-03-06T08:00', finish: '2026-03-06T17:00', critical: true };
        const result = portfolioInsights(
            [second, independent, first],
            edges,
            {
                tasks: {
                    1: outcome,
                    2: { ...outcome, start: '2026-03-09T08:00', finish: '2026-03-09T17:00' },
                    3: { ...outcome, critical: false },
                    4: outcome,
                },
            },
            new Map([
                [first.id, 1],
                [second.id, 2],
                [independent.id, 3],
                [4, 4],
            ]),
        );
        expect(result.crossProject.map(({ edge }) => edge.id)).toEqual([1]);
        expect(result.critical.map(({ issue }) => issue.id)).toEqual([1, 2]);
    });
    it('subtracts weekday daysOff from workdays without double-counting weekends or duplicates', () => {
        // 2026-03-06 (Fri) .. 2026-03-10 (Tue) has 3 weekdays (Fri, Mon, Tue)
        expect(workdays(day('2026-03-06'), day('2026-03-10'))).toBe(3);
        expect(
            workdays(day('2026-03-06'), day('2026-03-10'), ['2026-03-09', '2026-03-09', '2026-03-07', '2026-03-20']),
        ).toBe(2);
    });
});
