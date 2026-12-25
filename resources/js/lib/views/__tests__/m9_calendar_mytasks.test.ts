import { describe, expect, it } from 'vite-plus/test';

import { EMPTY_FILTERS } from '../../../components/boards/boardView';
import type { ProjectPreferences } from '../../../hooks/useProjectPreferences';
import type { CalendarIssueDto, CalendarReleaseDto, CalendarSprintDto } from '../../../types/views';
import {
    fitWeekLanes,
    isWeekendOnly,
    packWeekLanes,
    buildCalendarGrid,
    captureCalendarPinSettings,
    clipRangeToWeek,
    computeDroppedIssueDates,
    resizeIssueDates,
    computeDueBucket,
    filtersToQueryParams,
    getReleaseMilestoneDate,
    hasCalendarFilterInQuery,
    layoutWeekSegments,
    mapReleaseRange,
    mapSprintRange,
    matchesCalendarFilters,
    navigateAnchorDate,
    normalizeIssueDateRange,
    queryParamsToFilters,
} from '../calendarUtils';
import { canCapturePinSnapshot, latestPreferences } from '../preferenceWrites';

describe('Calendar pin snapshots', () => {
    it('captures the displayed mode after the preference PATCH and before the Calendar GET settles', () => {
        const oldPage = { view: 'month', preferences: { _revision: 1 } };
        const displayedMode = 'week';
        const confirmed: ProjectPreferences = {
            _revision: 2,
            viewSettings: { calendar: { calendarMode: 'week', showKey: false } },
        };
        const preferences = latestPreferences<ProjectPreferences>(oldPage.preferences, confirmed);
        expect(canCapturePinSnapshot(preferences, confirmed, false)).toBe(true);

        const snapshot = captureCalendarPinSettings(displayedMode, preferences.viewSettings?.calendar);

        expect(snapshot.calendarMode).toBe('week');
        expect(snapshot.calendarMode).not.toBe(oldPage.view);
        expect(snapshot.showKey).toBe(false);
    });

    it('captures a URL-selected mode even when it differs from the saved setting', () => {
        const snapshot = captureCalendarPinSettings('month', { calendarMode: 'week' }, { weekends: true });

        expect(snapshot).toMatchObject({ calendarMode: 'month', weekends: true });
    });
});

function makeCalendarIssue(overrides: Partial<CalendarIssueDto> = {}): CalendarIssueDto {
    return {
        id: overrides.id ?? 1,
        project_id: overrides.project_id ?? 1,
        key: overrides.key ?? 'CAL-1',
        summary: overrides.summary ?? 'Sample calendar task',
        issue_type_id: overrides.issue_type_id ?? 1,
        status_id: overrides.status_id ?? 1,
        priority_id: overrides.priority_id ?? 2,
        assignee_id: overrides.assignee_id ?? null,
        sprint_id: overrides.sprint_id ?? null,
        is_flagged: overrides.is_flagged ?? false,
        epic_id: overrides.epic_id ?? null,
        start_date: overrides.start_date !== undefined ? overrides.start_date : null,
        due_date: overrides.due_date !== undefined ? overrides.due_date : null,
        story_points: overrides.story_points ?? 3,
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
        status: overrides.status ?? {
            id: 1,
            organization_id: 1,
            name: 'To Do',
            slug: 'to-do',
            category: 'to_do',
            description: null,
            is_system: true,
        },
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
        assignee: overrides.assignee ?? null,
        labels: overrides.labels ?? [],
    };
}

describe('calendarUtils grid & navigation', () => {
    it('builds Monday-first month and week grids with accurate boundaries and today markers', () => {
        const monthGrid = buildCalendarGrid('month', '2026-12-14', '2026-12-14');
        expect(monthGrid.view).toBe('month');
        expect(monthGrid.rangeStart).toBe('2026-11-30');
        expect(monthGrid.rangeEnd).toBe('2027-01-03');
        expect(monthGrid.weeks).toHaveLength(5);
        expect(monthGrid.days).toHaveLength(35);

        const dec14 = monthGrid.days.find((d) => d.date === '2026-12-14')!;
        expect(dec14.isToday).toBe(true);
        expect(dec14.inCurrentMonth).toBe(true);
        expect(dec14.isWeekend).toBe(false);

        const nov30 = monthGrid.days[0];
        expect(nov30.inCurrentMonth).toBe(false);

        const weekGrid = buildCalendarGrid('week', '2026-12-16', '2026-12-14');
        expect(weekGrid.weeks).toHaveLength(1);
        expect(weekGrid.rangeStart).toBe('2026-12-14');
        expect(weekGrid.rangeEnd).toBe('2026-12-20');
        expect(weekGrid.days[6].isWeekend).toBe(true);
    });

    it('navigates months with end-of-month clamping and weeks by 7 days', () => {
        expect(navigateAnchorDate('month', '2027-01-31', 1)).toBe('2027-02-28');
        expect(navigateAnchorDate('month', '2026-12-14', -1)).toBe('2026-11-14');
        expect(navigateAnchorDate('week', '2026-12-14', 1)).toBe('2026-12-21');
        expect(navigateAnchorDate('week', '2026-12-14', -1)).toBe('2026-12-07');
    });
});

describe('calendarUtils spans, clipping, sprints, releases & drag-drop', () => {
    it('resizes across weekends, anchors one-sided dates and clamps crossed edges', () => {
        const friday = { start_date: null, due_date: '2026-12-11' };
        const extended = resizeIssueDates(friday, 'end', '2026-12-14');
        expect(extended).toEqual({ start_date: '2026-12-11', due_date: '2026-12-14' });
        expect(resizeIssueDates(extended, 'start', '2026-12-16')).toEqual({
            start_date: '2026-12-14',
            due_date: '2026-12-14',
        });
        expect(resizeIssueDates(extended, 'end', '2026-12-01')).toEqual({
            start_date: '2026-12-11',
            due_date: '2026-12-11',
        });
    });
    it('clips multi-week issue bars and packs non-overlapping lanes', () => {
        const grid = buildCalendarGrid('month', '2026-12-14');
        const issueA = makeCalendarIssue({ id: 1, start_date: '2026-12-11', due_date: '2026-12-16' });
        const issueB = makeCalendarIssue({ id: 2, start_date: '2026-12-15', due_date: '2026-12-17' });
        const issueC = makeCalendarIssue({ id: 3, start_date: '2026-12-18', due_date: '2026-12-19' });

        const segmentsByWeek = layoutWeekSegments(
            [issueA, issueB, issueC],
            (it) => normalizeIssueDateRange(it),
            grid.weeks,
        );

        const w2 = segmentsByWeek[1];
        expect(w2).toHaveLength(1);
        expect(w2[0].startCol).toBe(4);
        expect(w2[0].spanCols).toBe(3);
        expect(w2[0].startsBeforeWeek).toBe(false);
        expect(w2[0].endsAfterWeek).toBe(true);

        const w3 = segmentsByWeek[2];
        expect(w3).toHaveLength(3);
        const segA = w3.find((s) => s.item.id === 1)!;
        const segB = w3.find((s) => s.item.id === 2)!;
        const segC = w3.find((s) => s.item.id === 3)!;
        expect(segA.startsBeforeWeek).toBe(true);
        expect(segA.spanCols).toBe(3);
        expect(segA.lane).toBe(0);
        expect(segB.lane).toBe(1);
        expect(segC.lane).toBe(0);

        expect(clipRangeToWeek('2026-12-01', '2026-12-02', grid.weeks[2])).toBeNull();
    });

    it('shares lanes between kinds and folds the ones that do not fit into a count per day', () => {
        const grid = buildCalendarGrid('week', '2026-12-14');
        const week = (start: string, end: string) =>
            layoutWeekSegments([{ start, end }], (range) => range, grid.weeks)[0];
        const lanes = packWeekLanes([
            ...week('2026-12-16', '2026-12-16'),
            ...week('2026-12-14', '2026-12-15'),
            ...week('2026-12-15', '2026-12-17'),
            ...week('2026-12-16', '2026-12-18'),
        ]);
        expect(lanes.map((lane) => lane.length)).toEqual([2, 1, 1]);
        expect(fitWeekLanes(lanes, 3, 7)).toEqual({ visible: lanes, hiddenByDay: [0, 0, 0, 0, 0, 0, 0] });
        expect(fitWeekLanes(lanes, 2, 7)).toEqual({ visible: [lanes[0], []], hiddenByDay: [0, 1, 2, 2, 1, 0, 0] });

        const alone = [...lanes, week('2026-12-17', '2026-12-17')];
        alone[1] = [...alone[1], ...week('2026-12-20', '2026-12-20')];
        expect(fitWeekLanes(alone, 2, 7).visible[1]).toEqual(week('2026-12-20', '2026-12-20'));
    });

    it('finds issues that a calendar without weekends never shows', () => {
        expect(isWeekendOnly({ start: '2026-12-19', end: '2026-12-20' })).toBe(true);
        expect(isWeekendOnly({ start: '2026-12-20', end: '2026-12-20' })).toBe(true);
        expect(isWeekendOnly({ start: '2026-12-20', end: '2026-12-21' })).toBe(false);
        expect(isWeekendOnly({ start: '2026-12-18', end: '2026-12-19' })).toBe(false);
    });

    it('maps Sprint and Release date ranges cleanly', () => {
        const sprint: CalendarSprintDto = {
            id: 1,
            project_id: 1,
            name: 'Sprint 1',
            goal: null,
            state: 'active',
            position: 0,
            start_date: '2026-12-14T00:00:00Z',
            end_date: '2026-12-28T00:00:00Z',
            started_at: null,
            closed_at: null,
        };
        expect(mapSprintRange(sprint)).toEqual({ start: '2026-12-14', end: '2026-12-28' });

        const release: CalendarReleaseDto = {
            id: 5,
            project_id: 1,
            name: 'v1.0',
            description: null,
            status: 'unreleased',
            start_date: '2026-12-01',
            release_date: '2026-12-20',
            released_at: null,
        };
        expect(getReleaseMilestoneDate(release)).toBe('2026-12-20');
        expect(mapReleaseRange(release)).toEqual({ start: '2026-12-01', end: '2026-12-20' });
    });

    it('computes drag-and-drop shifted dates preserving multi-day duration', () => {
        const multi = makeCalendarIssue({ start_date: '2026-12-14', due_date: '2026-12-17' });
        expect(computeDroppedIssueDates(multi, '2026-12-18', '2026-12-15')).toEqual({
            start_date: '2026-12-17',
            due_date: '2026-12-20',
        });

        expect(computeDroppedIssueDates(multi, '2026-12-20')).toEqual({
            start_date: '2026-12-20',
            due_date: '2026-12-23',
        });

        expect(computeDroppedIssueDates(makeCalendarIssue({ due_date: '2026-12-14' }), '2026-12-19')).toEqual({
            start_date: null,
            due_date: '2026-12-19',
        });

        expect(computeDroppedIssueDates(makeCalendarIssue({ start_date: '2026-12-14' }), '2026-12-19')).toEqual({
            start_date: '2026-12-19',
            due_date: null,
        });

        expect(computeDroppedIssueDates(makeCalendarIssue(), '2026-12-19')).toEqual({
            start_date: '2026-12-19',
            due_date: '2026-12-19',
        });
    });

    it('uses the clipped start of a continuation segment as the drag anchor', () => {
        const issue = makeCalendarIssue({ start_date: '2026-12-18', due_date: '2026-12-23' });
        const grid = buildCalendarGrid('week', '2026-12-21');
        const [[segment]] = layoutWeekSegments([issue], normalizeIssueDateRange, grid.weeks);
        expect(segment).toMatchObject({ startsBeforeWeek: true, sourceDate: '2026-12-21' });
        expect(computeDroppedIssueDates(issue, segment.sourceDate, segment.sourceDate)).toEqual({
            start_date: issue.start_date,
            due_date: issue.due_date,
        });
        expect(computeDroppedIssueDates(issue, '2026-12-23', segment.sourceDate)).toEqual({
            start_date: '2026-12-20',
            due_date: '2026-12-25',
        });
    });
});

describe('calendarUtils filter sync & due buckets', () => {
    it('round-trips BoardFilters <-> URL query params and matches issues accurately', () => {
        const filters = {
            ...EMPTY_FILTERS,
            text: 'deploy',
            assigneeIds: [7, 'none' as const],
            typeIds: [1, 2],
            priorityIds: [3],
            labelIds: [9],
            epicIds: ['none' as const],
            statusIds: [4],
        };

        const params = filtersToQueryParams(filters);
        const search = `?${new URLSearchParams(params).toString()}`;
        expect(hasCalendarFilterInQuery(search)).toBe(true);
        expect(hasCalendarFilterInQuery('?view=month&date=2026-12-14')).toBe(false);

        const parsed = queryParamsToFilters(search);
        expect(parsed.text).toBe('deploy');
        expect(parsed.assigneeIds).toEqual([7, 'none']);
        expect(parsed.typeIds).toEqual([1, 2]);
        expect(parsed.priorityIds).toEqual([3]);
        expect(parsed.labelIds).toEqual([9]);
        expect(parsed.epicIds).toEqual(['none']);
        expect(parsed.statusIds).toEqual([4]);

        const matchingIssue = makeCalendarIssue({
            summary: 'Deploy Calendar Service',
            assignee_id: 7,
            issue_type_id: 1,
            priority_id: 3,
            status_id: 4,
            epic_id: null,
            labels: [{ id: 9, organization_id: 1, name: 'frontend', color: '#0C66E4' }],
        });
        expect(matchesCalendarFilters(matchingIssue, filters)).toBe(true);
        expect(matchesCalendarFilters({ ...matchingIssue, assignee_id: 99 }, filters)).toBe(false);
    });

    it('computes My Tasks due buckets deterministically', () => {
        expect(computeDueBucket('2026-12-13', '2026-12-14')).toBe('overdue');
        expect(computeDueBucket('2026-12-14', '2026-12-14')).toBe('today');
        expect(computeDueBucket('2026-12-16', '2026-12-14')).toBe('this_week');
        expect(computeDueBucket('2026-12-21', '2026-12-14')).toBe('this_week');
        expect(computeDueBucket('2027-01-10', '2026-12-14')).toBe('later');
        expect(computeDueBucket(null, '2026-12-14')).toBe('no_due_date');
    });
});
