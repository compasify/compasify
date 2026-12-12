import { describe, expect, it } from 'vite-plus/test';
import { workload, type CapacityData } from '../capacity';
import { dateChanges, moveDates, outline, previewLinks, projectDocument, type PlanningTask } from '../scheduling';

const task: PlanningTask = {
    id: 7000000000,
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
});
