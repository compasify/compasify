import { describe, expect, it } from 'vite-plus/test';
import {
    buildListPatches,
    copyListCells,
    listCellRange,
    readListCells,
    visibleListIssues,
} from '../../../components/issues/listCells';
import { buildTableHierarchy } from '../../../components/issues/tableHierarchy';
import type { UserSummary } from '../../../types/auth';

import type { StatusDto } from '../../../types/issue';
import type { CustomFieldDto } from '../../../types/search';
import type {
    ConditionalFormattingRule,
    FormulaColumnConfig,
    RollupColumnConfig,
    TableIssueRowDto,
} from '../../../types/views';
import { evaluateConditionalFormatting, evaluateConditionalRule, getRowFieldValue } from '../conditionalFormatting';
import {
    evaluateAllFormulaColumns,
    evaluateFormula,
    formatFormulaValue,
    validateFormulaExpression,
} from '../formulaEngine';
import { computeAllRollups, formatRollupValue } from '../rollupEngine';
import { getDueDateBucket, groupTableIssues } from '../tableGrouping';

const TODO_STATUS: StatusDto = {
    id: 1,
    organization_id: 1,
    name: 'To Do',
    slug: 'to-do',
    category: 'to_do',
    description: null,
    is_system: true,
};

describe('List cell editing', () => {
    it('round trips a rectangular selection in visible order, including quoted text and empty cells', () => {
        const newer = makeIssue({ id: 2, summary: 'Fix "tab\there"\nand newline', story_points: null });
        const older = makeIssue({ id: 1 });
        const area = listCellRange(
            [newer, older].map((issue) => ({ groupKey: 'all', issue })),
            ['summary', 'story_points'],
            {
                anchor: { id: 1, groupKey: 'all', column: 'story_points' },
                end: { id: 2, groupKey: 'all', column: 'summary' },
            },
        );
        expect(area?.rows.map(({ issue }) => issue.id)).toEqual([2, 1]);
        expect(
            readListCells(
                copyListCells(
                    area!.rows.map(({ issue }) => issue),
                    area!.columns,
                ),
            ),
        ).toEqual([
            [newer.summary, ''],
            [older.summary, '5'],
        ]);
        expect(readListCells('one\ttwo\r\nthree\t\r\n')).toEqual([
            ['one', 'two'],
            ['three', ''],
        ]);
        expect(readListCells('"unclosed')).toBeNull();
    });

    it('anchors paste to the visible label occurrence and rejects duplicate issue rows in one batch', () => {
        const shared = makeIssue({ id: 1 });
        const first = makeIssue({ id: 2 });
        const second = makeIssue({ id: 3 });
        const occurrences = [
            { groupKey: 'label-a', issue: shared },
            { groupKey: 'label-a', issue: first },
            { groupKey: 'label-b', issue: shared },
            { groupKey: 'label-b', issue: second },
        ];
        const fromSecondGroup = { id: 1, groupKey: 'label-b', column: 'summary' } as const;
        const range = listCellRange(occurrences, ['summary'], { anchor: fromSecondGroup, end: fromSecondGroup });
        expect(range?.firstRow).toBe(2);
        expect(occurrences.slice(range?.firstRow).map(({ issue }) => issue.id)).toEqual([1, 3]);
        const rows = occurrences.slice(0, 3).map(({ issue }) => issue);
        expect(
            buildListPatches({
                rows,
                originalRows: rows,
                columns: ['summary'],
                data: [['A'], ['B'], ['C']],
                priorities: [],
                users: [],
                canAssign: false,
                keepUnchanged: false,
            }),
        ).toEqual({ row: 2, duplicate: true });
        expect(visibleListIssues(occurrences).map(({ id }) => id)).toEqual([1, 2, 3]);
    });

    it('selects only visible issues even when rows in the hierarchy are still in the filter result', () => {
        const parent = makeIssue({ id: 1 });
        const child = makeIssue({ id: 2, parent_id: 1 });
        const items = [parent, child].map((issue) => ({ kind: 'row' as const, groupKey: 'all', issue }));
        const visible = buildTableHierarchy(items, new Set(['all:1'])).filter((item) => item.kind === 'row');
        expect(visibleListIssues(visible).map(({ id }) => id)).toEqual([1]);
    });

    it('skips already applied input and permits editing a successful row with rebased date guards', () => {
        const succeeded = makeIssue({ id: 1, start_date: '2026-12-15' });
        const pending = makeIssue({ id: 2 });
        const options = {
            originalRows: [succeeded, pending],
            rows: [{ ...succeeded, start_date: '2026-12-16' }, pending],
            columns: ['start_date', 'due_date'] as const,
            priorities: [],
            users: [],
            canAssign: false,
            keepUnchanged: false,
            appliedValues: new Map([[1, ['2026-12-15', '2026-12-20']]]),
        };
        expect(
            buildListPatches({
                ...options,
                columns: [...options.columns],
                data: [['2026-12-15', '2026-12-20'], ['2026-12-14']],
            }),
        ).toMatchObject([{ row: { id: 2 }, patch: { start_date: '2026-12-14', expected_start_date: '2026-12-10' } }]);
        expect(
            buildListPatches({
                ...options,
                rows: options.originalRows,
                columns: [...options.columns],
                keepUnchanged: true,
                data: [['2026-12-10', '2026-12-20']],
            }),
        ).toMatchObject([{ row: { id: 1 }, patch: { start_date: '2026-12-10', expected_start_date: '2026-12-15' } }]);
    });

    it('sends one patch per issue, keeps date preconditions, and rejects invalid assignments and dates', () => {
        const rows = [makeIssue({ id: 3 }), makeIssue({ id: 7 })];
        const assignee: UserSummary = {
            id: 9,
            name: 'Khánh',
            email: 'k@example.com',
            avatar_url: null,
            job_title: null,
            department: null,
            timezone: 'UTC',
            locale: 'vi',
            theme: 'system',
            email_verified_at: null,
            active_organization_id: null,
            has_password: true,
            provider: null,
        };
        const options = {
            rows,
            originalRows: rows,
            priorities: [],
            keepUnchanged: false,
            users: [assignee],
            canAssign: true,
        };
        const data = [
            ['New summary', '4', '2026-12-18', 'k@example.com'],
            ['Issue 7', '', '', ''],
        ];
        const columns = ['summary', 'story_points', 'start_date', 'assignee_id'] as const;
        expect(buildListPatches({ ...options, columns: [...columns], data })).toMatchObject([
            {
                row: { id: 3 },
                patch: {
                    summary: 'New summary',
                    story_points: 4,
                    start_date: '2026-12-18',
                    expected_start_date: '2026-12-10',
                    expected_due_date: '2026-12-20',
                    assignee_id: 9,
                },
            },
            { row: { id: 7 }, patch: { story_points: null, start_date: null } },
        ]);
        expect(buildListPatches({ ...options, columns: [...columns], data, canAssign: false })).toEqual({
            row: 0,
            column: 'assignee_id',
        });
        expect(buildListPatches({ ...options, columns: ['start_date'], data: [['2026-02-30']] })).toEqual({
            row: 0,
            column: 'start_date',
        });
        expect(buildListPatches({ ...options, columns: ['start_date'], data: [['2026-12-21']] })).toEqual({
            row: 0,
            column: 'due_date',
        });
    });
});

const IN_PROGRESS_STATUS: StatusDto = {
    id: 2,
    organization_id: 1,
    name: 'In Progress',
    slug: 'in-progress',
    category: 'in_progress',
    description: null,
    is_system: true,
};

const DONE_STATUS: StatusDto = {
    id: 3,
    organization_id: 1,
    name: 'Done',
    slug: 'done',
    category: 'done',
    description: null,
    is_system: true,
};

function makeIssue(overrides: Partial<TableIssueRowDto> = {}): TableIssueRowDto {
    const id = overrides.id ?? 1;
    return {
        id,
        key: overrides.key ?? `PRJ-${id}`,
        issue_number: overrides.issue_number ?? id,
        summary: overrides.summary ?? `Issue ${id}`,
        issue_type_id: overrides.issue_type_id ?? 1,
        issue_type: overrides.issue_type ?? {
            id: 1,
            organization_id: 1,
            name: 'Task',
            slug: 'task',
            description: null,
            icon: 'check-square',
            color: '#4BADE8',
            hierarchy_level: 1,
            is_subtask: false,
            is_system: true,
        },
        status_id: overrides.status_id ?? 1,
        status: overrides.status ?? TODO_STATUS,
        priority_id: overrides.priority_id ?? 2,
        priority: overrides.priority ?? {
            id: 2,
            organization_id: 1,
            name: 'Medium',
            slug: 'medium',
            rank: 2,
            color: '#E56910',
            icon: 'equal',
            is_default: true,
        },
        assignee_id: overrides.assignee_id ?? null,
        assignee: overrides.assignee ?? null,
        team_id: overrides.team_id ?? null,
        team: overrides.team ?? null,
        sprint_id: overrides.sprint_id ?? null,
        sprint: overrides.sprint ?? null,
        parent_id: overrides.parent_id ?? null,
        epic_id: overrides.epic_id ?? null,
        story_points: overrides.story_points !== undefined ? overrides.story_points : 5,
        original_estimate_minutes:
            overrides.original_estimate_minutes !== undefined ? overrides.original_estimate_minutes : 240,
        remaining_estimate_minutes:
            overrides.remaining_estimate_minutes !== undefined ? overrides.remaining_estimate_minutes : 120,
        time_spent_minutes: overrides.time_spent_minutes ?? 60,
        start_date: overrides.start_date !== undefined ? overrides.start_date : '2026-12-10',
        due_date: overrides.due_date !== undefined ? overrides.due_date : '2026-12-20',
        labels: overrides.labels ?? [],
        custom_fields: overrides.custom_fields ?? {},
        is_flagged: overrides.is_flagged ?? false,
        archived_at: overrides.archived_at ?? null,
        created_at: overrides.created_at ?? '2026-12-01T00:00:00Z',
        updated_at: overrides.updated_at ?? '2026-12-02T00:00:00Z',
    };
}

const sampleCustomFields: CustomFieldDto[] = [
    {
        id: 10,
        organization_id: 1,
        name: 'Risk Score',
        field_key: 'risk_score',
        field_type: 'number',
        description: null,
        options: [],
        contexts: [],
    },
];

describe('formulaEngine', () => {
    it('evaluates arithmetic, operator precedence, boolean logic, and built-in functions', () => {
        const row = makeIssue({
            id: 1,
            key: 'ENG-42',
            summary: 'Optimize query planner',
            story_points: 8,
            original_estimate_minutes: 480,
            start_date: '2026-12-01',
            due_date: '2026-12-11',
            custom_fields: { cf_10: 12.5 },
        });

        expect(evaluateFormula('2 + 3 * 4', { row })).toEqual({ ok: true, value: 14 });
        expect(evaluateFormula('(2 + 3) * -4', { row })).toEqual({ ok: true, value: -20 });
        expect(evaluateFormula('10 % 3', { row })).toEqual({ ok: true, value: 1 });
        expect(
            evaluateFormula(
                'IF({story_points} >= 8 && CONTAINS({summary}, "planner"), ROUND({original_estimate_minutes} / 60 / {story_points}, 2), 0)',
                { row },
            ),
        ).toEqual({ ok: true, value: 1 });

        expect(evaluateFormula('SUM(1, 2, {story_points}, NULL)', { row })).toEqual({ ok: true, value: 11 });
        expect(evaluateFormula('AVG(2, 4, 6)', { row })).toEqual({ ok: true, value: 4 });
        expect(evaluateFormula('MIN(10, 3, 7)', { row })).toEqual({ ok: true, value: 3 });
        expect(evaluateFormula('MAX(10, 3, 7)', { row })).toEqual({ ok: true, value: 10 });
        expect(evaluateFormula('FLOOR(3.9) + CEIL(3.1) + ABS(-2)', { row })).toEqual({ ok: true, value: 9 });
        expect(evaluateFormula('COALESCE("", NULL, {key})', { row })).toEqual({ ok: true, value: 'ENG-42' });
        expect(evaluateFormula('CONCAT(UPPER("eng"), "-", LEN({key}))', { row })).toEqual({
            ok: true,
            value: 'ENG-6',
        });
        expect(evaluateFormula('LOWER("ABC")', { row })).toEqual({ ok: true, value: 'abc' });
        expect(evaluateFormula('DAYS_BETWEEN({start_date}, {due_date})', { row })).toEqual({ ok: true, value: 10 });
        expect(evaluateFormula('TODAY()', { row, today: '2026-12-14' })).toEqual({
            ok: true,
            value: '2026-12-14',
        });
        expect(evaluateFormula('IS_EMPTY("") && !IS_EMPTY({key})', { row })).toEqual({ ok: true, value: true });
    });

    it('resolves {custom.*}, {cf_*}, {rollup.*}, and {formula.*} references', () => {
        const row = makeIssue({
            story_points: 4,
            custom_fields: { cf_10: 3 },
        });
        const formulaColumns: FormulaColumnConfig[] = [
            {
                id: 'f1',
                key: 'weighted',
                name: 'Weighted',
                expression: '{story_points} * {custom.risk_score}',
                format: 'number',
            },
            {
                id: 'f2',
                key: 'with_rollup',
                name: 'With Rollup',
                expression: '{formula.weighted} + {rollup.child_pts}',
                format: 'number',
            },
        ];

        const results = evaluateAllFormulaColumns(
            row,
            formulaColumns,
            { child_pts: 10 },
            sampleCustomFields,
            '2026-12-14',
        );

        expect(results.weighted).toEqual({ ok: true, value: 12 });
        expect(results.with_rollup).toEqual({ ok: true, value: 22 });
        expect(formatFormulaValue(results.with_rollup, 'currency')).toBe('$22.00');
        expect(evaluateFormula('{cf_10} * 2', { row, customFields: sampleCustomFields })).toEqual({
            ok: true,
            value: 6,
        });
    });

    it('returns typed errors for DIV_ZERO, UNKNOWN_FIELD, SYNTAX_ERROR, TYPE_ERROR, and CYCLE', () => {
        const row = makeIssue({ story_points: 0 });

        const divZero = evaluateFormula('10 / {story_points}', { row });
        expect(divZero.ok).toBe(false);
        if (!divZero.ok) expect(divZero.code).toBe('DIV_ZERO');
        expect(formatFormulaValue(divZero)).toBe('#DIV/0!');

        const unknown = evaluateFormula('{nonexistent_field} + 1', { row });
        expect(unknown.ok).toBe(false);
        if (!unknown.ok) expect(unknown.code).toBe('UNKNOWN_FIELD');
        expect(formatFormulaValue(unknown)).toBe('#FIELD!');

        const syntax = evaluateFormula('IF(1, 2', { row });
        expect(syntax.ok).toBe(false);
        if (!syntax.ok) expect(syntax.code).toBe('SYNTAX_ERROR');
        expect(formatFormulaValue(syntax)).toBe('#ERR!');

        const typeErr = evaluateFormula('"not-a-number" * 2', { row });
        expect(typeErr.ok).toBe(false);
        if (!typeErr.ok) expect(typeErr.code).toBe('TYPE_ERROR');

        const cyclicCols: FormulaColumnConfig[] = [
            { id: 'a', key: 'a', name: 'A', expression: '{formula.b} + 1', format: 'number' },
            { id: 'b', key: 'b', name: 'B', expression: '{formula.a} + 1', format: 'number' },
        ];
        const cycleRes = evaluateAllFormulaColumns(row, cyclicCols);
        expect(cycleRes.a.ok).toBe(false);
        if (!cycleRes.a.ok) expect(cycleRes.a.code).toBe('CYCLE');
        expect(formatFormulaValue(cycleRes.a)).toBe('#CYCLE!');

        expect(validateFormulaExpression('x'.repeat(501)).valid).toBe(false);
        expect(validateFormulaExpression('{story_points} * 2').valid).toBe(true);
    });
});

describe('rollupEngine', () => {
    it('computes sum, avg, min, max, count, and percent_done across Epic -> Story -> Subtask trees', () => {
        const epic = makeIssue({ id: 1, key: 'PRJ-1', story_points: 0, due_date: null });
        const story1 = makeIssue({
            id: 2,
            key: 'PRJ-2',
            epic_id: 1,
            story_points: 5,
            due_date: '2026-12-18',
            status_id: DONE_STATUS.id,
            status: DONE_STATUS,
            custom_fields: { cf_10: 20 },
        });
        const story2 = makeIssue({
            id: 3,
            key: 'PRJ-3',
            epic_id: 1,
            story_points: 3,
            due_date: '2026-12-24',
            status_id: TODO_STATUS.id,
            status: TODO_STATUS,
            custom_fields: { cf_10: 40 },
        });
        const subtask = makeIssue({
            id: 4,
            key: 'PRJ-4',
            parent_id: 3,
            epic_id: 1,
            story_points: 2,
            due_date: '2026-12-22',
            status_id: DONE_STATUS.id,
            status: DONE_STATUS,
        });
        const standalone = makeIssue({ id: 5, key: 'PRJ-5', story_points: 1 });

        const issues = [epic, story1, story2, subtask, standalone];
        const cols: RollupColumnConfig[] = [
            {
                id: 'r_sum',
                key: 'sum_pts',
                name: 'Sum Pts',
                source_field: 'story_points',
                aggregation: 'sum',
                scope: 'direct',
            },
            {
                id: 'r_avg',
                key: 'avg_pts',
                name: 'Avg Pts',
                source_field: 'story_points',
                aggregation: 'avg',
                scope: 'direct',
            },
            {
                id: 'r_min',
                key: 'min_due',
                name: 'Min Due',
                source_field: 'due_date',
                aggregation: 'min',
                scope: 'direct',
            },
            {
                id: 'r_max',
                key: 'max_due',
                name: 'Max Due',
                source_field: 'due_date',
                aggregation: 'max',
                scope: 'direct',
            },
            {
                id: 'r_cnt',
                key: 'cnt',
                name: 'Count',
                source_field: 'status',
                aggregation: 'count',
                scope: 'subtree',
            },
            {
                id: 'r_pct',
                key: 'pct',
                name: '% Done',
                source_field: 'status',
                aggregation: 'percent_done',
                scope: 'direct',
            },
            {
                id: 'r_cf',
                key: 'cf_sum',
                name: 'CF Sum',
                source_field: 'cf_10',
                aggregation: 'sum',
                scope: 'direct',
            },
        ];

        const rollups = computeAllRollups(issues, cols);
        const epicVals = rollups.get(epic.id)!;
        expect(epicVals.sum_pts).toBe(10);
        expect(epicVals.avg_pts).toBeCloseTo(10 / 3, 5);
        expect(epicVals.min_due).toBe('2026-12-18');
        expect(epicVals.max_due).toBe('2026-12-24');
        expect(epicVals.cnt).toBe(3);
        expect(epicVals.pct).toBe(66.7);
        expect(epicVals.cf_sum).toBe(60);
        expect(formatRollupValue(epicVals.pct, cols[5])).toBe('66.7%');

        const standaloneVals = rollups.get(standalone.id)!;
        expect(standaloneVals.cnt).toBe(0);
        expect(standaloneVals.sum_pts).toBeNull();
        expect(standaloneVals.pct).toBeNull();
        expect(formatRollupValue(standaloneVals.pct, cols[5])).toBe('—');
    });

    it('guards against parent cycles in subtree rollups', () => {
        const a = makeIssue({ id: 10, parent_id: 11, story_points: 3 });
        const b = makeIssue({ id: 11, parent_id: 10, story_points: 7 });
        const map = computeAllRollups(
            [a, b],
            [{ id: 'r1', key: 'pts', name: 'Pts', source_field: 'story_points', aggregation: 'sum', scope: 'subtree' }],
        );
        expect(map.get(10)?.pts).toBe(7);
        expect(map.get(11)?.pts).toBe(3);
    });
});

describe('tableGrouping at 10,000+ issue scale', () => {
    it('groups dates chronologically and separates zero from missing numeric values', () => {
        const issues = [
            makeIssue({ id: 1, start_date: null, story_points: null, original_estimate_minutes: null }),
            makeIssue({ id: 2, start_date: '2026-12-20', story_points: 10, original_estimate_minutes: 90 }),
            makeIssue({ id: 3, start_date: '2026-12-10', story_points: 0, original_estimate_minutes: 0 }),
        ];
        const headers = (groupBy: string) =>
            groupTableIssues({ issues, groupBy })
                .filter((item) => item.kind === 'group')
                .map((item) => item.label);
        expect(headers('start_date')).toEqual(['2026-12-10', '2026-12-20', '—']);
        expect(headers('story_points')).toEqual(['0', '10', '—']);
        expect(headers('original_estimate_minutes')).toEqual(['0m', '90m', '—']);
    });

    it('groups and flattens 10,500 synthetic issues accurately within performance budget', () => {
        const statuses = [TODO_STATUS, IN_PROGRESS_STATUS, DONE_STATUS];
        const priorities = [
            {
                id: 1,
                organization_id: 1,
                name: 'High',
                slug: 'high',
                rank: 1,
                color: '#C9372C',
                icon: 'arrow-up',
                is_default: false,
            },
            {
                id: 2,
                organization_id: 1,
                name: 'Medium',
                slug: 'medium',
                rank: 2,
                color: '#E56910',
                icon: 'equal',
                is_default: true,
            },
        ];

        const issues: TableIssueRowDto[] = Array.from({ length: 10_500 }, (_, idx) => {
            const st = statuses[idx % 3];
            const pr = priorities[idx % 2];
            return makeIssue({
                id: idx + 1,
                key: `SCALE-${idx + 1}`,
                status_id: st.id,
                status: st,
                priority_id: pr.id,
                priority: pr,
                story_points: (idx % 5) + 1,
                due_date:
                    idx % 4 === 0 ? '2026-12-10' : idx % 4 === 1 ? '2026-12-14' : idx % 4 === 2 ? '2026-12-18' : null,
                labels: idx % 2 === 0 ? [{ id: 1, organization_id: 1, name: 'backend', color: '#0C66E4' }] : [],
                custom_fields: { cf_10: idx % 2 === 0 ? 'Tier1' : 'Tier2' },
            });
        });

        const t0 = performance.now();
        const flatByStatus = groupTableIssues({ issues, groupBy: 'status', todayIso: '2026-12-14' });
        const elapsedMs = performance.now() - t0;

        expect(elapsedMs).toBeLessThan(250);
        const groupHeaders = flatByStatus.filter((i) => i.kind === 'group');
        const rowItems = flatByStatus.filter((i) => i.kind === 'row');
        expect(groupHeaders).toHaveLength(3);
        expect(rowItems).toHaveLength(10_500);
        for (const hdr of groupHeaders) {
            if (hdr.kind === 'group') {
                expect(hdr.count).toBe(3_500);
                expect(hdr.sumPoints).toBe(10_500);
            }
        }

        const collapsed = groupTableIssues({
            issues,
            groupBy: 'status',
            collapsedGroups: new Set(['status:1']),
        });
        expect(collapsed.filter((i) => i.kind === 'row')).toHaveLength(7_000);

        const byDue = groupTableIssues({ issues: issues.slice(0, 12), groupBy: 'due_date', todayIso: '2026-12-14' });
        expect(byDue.filter((i) => i.kind === 'group').map((g) => g.groupKey)).toEqual(
            ['due:overdue', 'due:today', 'due:this_week', 'due:later', 'due:no_due_date'].filter((k) =>
                byDue.some((g) => g.groupKey === k),
            ),
        );

        expect(getDueDateBucket('2026-12-10', 'done', '2026-12-14')).toBe('later');
        expect(getDueDateBucket('2026-12-10', 'to_do', '2026-12-14')).toBe('overdue');
        expect(getDueDateBucket('2026-12-14', 'to_do', '2026-12-14')).toBe('today');
        expect(getDueDateBucket('2026-12-17', 'to_do', '2026-12-14')).toBe('this_week');
        expect(getDueDateBucket(null, 'to_do', '2026-12-14')).toBe('no_due_date');
    });
});

describe('conditionalFormatting', () => {
    it('evaluates all operators, priority precedence, row vs cell targets, and hex sanitization', () => {
        const overdueIssue = makeIssue({
            id: 1,
            summary: 'Urgent production outage',
            story_points: 13,
            due_date: '2026-12-10',
            status_id: TODO_STATUS.id,
            status: TODO_STATUS,
            custom_fields: { cf_10: 95 },
        });
        const doneIssue = makeIssue({
            id: 2,
            due_date: '2026-12-10',
            status_id: DONE_STATUS.id,
            status: DONE_STATUS,
        });

        const rules: ConditionalFormattingRule[] = [
            {
                id: 'r_disabled',
                enabled: false,
                priority: 0,
                field: 'summary',
                operator: 'contains',
                value: 'Urgent',
                target: 'row',
                tone: 'purple',
            },
            {
                id: 'r_low_prio',
                enabled: true,
                priority: 10,
                field: 'story_points',
                operator: 'gt',
                value: 5,
                target: 'row',
                tone: 'warning',
            },
            {
                id: 'r_high_prio',
                enabled: true,
                priority: 1,
                field: 'due_date',
                operator: 'is_overdue',
                target: 'row',
                tone: 'danger',
                bg_color: '#FEE2E2',
                text_color: 'javascript:alert(1)',
            },
            {
                id: 'r_cell_pts',
                enabled: true,
                priority: 2,
                field: 'story_points',
                operator: 'between',
                value: 8,
                value_to: 21,
                target: 'cell',
                tone: 'info',
            },
        ];

        const styles = evaluateConditionalFormatting(overdueIssue, rules, undefined, undefined, '2026-12-14');
        expect(styles.rowStyle?.ruleId).toBe('r_high_prio');
        expect(styles.rowStyle?.tone).toBe('danger');
        expect(styles.rowStyle?.bgColor).toBe('#FEE2E2');
        expect(styles.rowStyle?.textColor).toBeNull();
        expect(styles.cellStyles.story_points?.ruleId).toBe('r_cell_pts');

        const doneStyles = evaluateConditionalFormatting(doneIssue, rules, undefined, undefined, '2026-12-14');
        expect(doneStyles.rowStyle).toBeNull();

        expect(
            evaluateConditionalRule(
                {
                    id: 'c1',
                    enabled: true,
                    priority: 1,
                    field: 'summary',
                    operator: 'contains',
                    value: 'Outage',
                    target: 'cell',
                    tone: 'danger',
                },
                getRowFieldValue(overdueIssue, 'summary'),
                overdueIssue,
            ),
        ).toBe(true);
        expect(
            evaluateConditionalRule(
                {
                    id: 'c2',
                    enabled: true,
                    priority: 1,
                    field: 'cf_10',
                    operator: 'gte',
                    value: 95,
                    target: 'cell',
                    tone: 'success',
                },
                getRowFieldValue(overdueIssue, 'cf_10'),
                overdueIssue,
            ),
        ).toBe(true);
        expect(
            evaluateConditionalRule(
                {
                    id: 'c3',
                    enabled: true,
                    priority: 1,
                    field: 'assignee',
                    operator: 'is_empty',
                    target: 'cell',
                    tone: 'neutral',
                },
                getRowFieldValue(overdueIssue, 'assignee'),
                overdueIssue,
            ),
        ).toBe(true);
    });
});
