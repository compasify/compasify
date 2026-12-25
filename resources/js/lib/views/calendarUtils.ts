import type { BoardFilters } from '../../components/boards/boardView';
import type { ProjectViewSettings } from '../../hooks/useProjectPreferences';
import type {
    CalendarIssueDto,
    CalendarReleaseDto,
    CalendarSprintDto,
    CalendarViewMode,
    DueDateBucket,
} from '../../types/views';

export function captureCalendarPinSettings(
    viewMode: CalendarViewMode,
    settings?: ProjectViewSettings,
    defaults?: Pick<ProjectViewSettings, 'weekends' | 'showKey' | 'showSprints' | 'showReleases'>,
): ProjectViewSettings {
    return {
        ...settings,
        weekends: settings?.weekends ?? defaults?.weekends,
        showKey: settings?.showKey ?? defaults?.showKey,
        showSprints: settings?.showSprints ?? defaults?.showSprints,
        showReleases: settings?.showReleases ?? defaults?.showReleases,
        calendarMode: viewMode,
    };
}

export interface DateRange {
    start: string;
    end: string;
}

export interface CalendarDayCell {
    date: string;
    dayOfMonth: number;
    inCurrentMonth: boolean;
    isToday: boolean;
    isWeekend: boolean;
}

export interface CalendarGrid {
    view: CalendarViewMode;
    anchorDate: string;
    rangeStart: string;
    rangeEnd: string;
    weeks: CalendarDayCell[][];
    days: CalendarDayCell[];
}

export interface WeekSpanSegment<T> {
    item: T;
    weekIndex: number;
    sourceDate: string;
    startCol: number;
    spanCols: number;
    startsBeforeWeek: boolean;
    endsAfterWeek: boolean;
    lane: number;
}

export interface DroppedIssueDates {
    start_date: string | null;
    due_date: string | null;
}

const DAY_MS = 24 * 60 * 60 * 1000;
const ISO_DATE_RE = /^\d{4}-\d{2}-\d{2}$/;

export function isValidIsoDate(value: string | null | undefined): value is string {
    if (!value) return false;
    const head = value.slice(0, 10);
    if (!ISO_DATE_RE.test(head)) return false;
    const [y, m, d] = head.split('-').map(Number);
    const dt = new Date(Date.UTC(y, m - 1, d));
    return dt.getUTCFullYear() === y && dt.getUTCMonth() === m - 1 && dt.getUTCDate() === d;
}

export function parseIsoDateUtc(dateStr: string): Date {
    const head = dateStr.slice(0, 10);
    const [y, m, d] = head.split('-').map(Number);
    return new Date(Date.UTC(y || 1970, (m || 1) - 1, d || 1));
}

export function formatIsoDateUtc(date: Date): string {
    const y = date.getUTCFullYear();
    const m = String(date.getUTCMonth() + 1).padStart(2, '0');
    const d = String(date.getUTCDate()).padStart(2, '0');
    return `${y}-${m}-${d}`;
}

/** Today where the user is; the server only knows the UTC date. */
export function localToday(now = new Date()): string {
    return formatIsoDateUtc(new Date(now.getTime() - now.getTimezoneOffset() * 60_000));
}

export function addDays(dateStr: string, days: number): string {
    const dt = parseIsoDateUtc(dateStr);
    return formatIsoDateUtc(new Date(dt.getTime() + days * DAY_MS));
}

export function diffDays(startDateStr: string, endDateStr: string): number {
    const start = parseIsoDateUtc(startDateStr).getTime();
    const end = parseIsoDateUtc(endDateStr).getTime();
    return Math.round((end - start) / DAY_MS);
}

/** 0 = Monday .. 6 = Sunday */
export function getMondayOffset(dateStr: string): number {
    const day = parseIsoDateUtc(dateStr).getUTCDay();
    return (day + 6) % 7;
}

export function navigateAnchorDate(view: CalendarViewMode, anchorDate: string, direction: -1 | 1): string {
    if (view === 'week') {
        return addDays(anchorDate, direction * 7);
    }
    const dt = parseIsoDateUtc(anchorDate);
    const year = dt.getUTCFullYear();
    const month = dt.getUTCMonth();
    const day = dt.getUTCDate();
    const targetFirst = new Date(Date.UTC(year, month + direction, 1));
    const daysInTargetMonth = new Date(
        Date.UTC(targetFirst.getUTCFullYear(), targetFirst.getUTCMonth() + 1, 0),
    ).getUTCDate();
    const clampedDay = Math.min(day, daysInTargetMonth);
    return formatIsoDateUtc(new Date(Date.UTC(targetFirst.getUTCFullYear(), targetFirst.getUTCMonth(), clampedDay)));
}

export function buildCalendarGrid(view: CalendarViewMode, anchorDate: string, today?: string): CalendarGrid {
    const safeAnchor = isValidIsoDate(anchorDate) ? anchorDate.slice(0, 10) : formatIsoDateUtc(new Date());
    const safeToday = today && isValidIsoDate(today) ? today.slice(0, 10) : '';
    const anchorUtc = parseIsoDateUtc(safeAnchor);
    const anchorYear = anchorUtc.getUTCFullYear();
    const anchorMonth = anchorUtc.getUTCMonth();

    let rangeStart: string;
    let rangeEnd: string;

    if (view === 'week') {
        const offset = getMondayOffset(safeAnchor);
        rangeStart = addDays(safeAnchor, -offset);
        rangeEnd = addDays(rangeStart, 6);
    } else {
        const firstOfMonth = formatIsoDateUtc(new Date(Date.UTC(anchorYear, anchorMonth, 1)));
        const lastOfMonth = formatIsoDateUtc(new Date(Date.UTC(anchorYear, anchorMonth + 1, 0)));
        const startOffset = getMondayOffset(firstOfMonth);
        const endOffset = 6 - getMondayOffset(lastOfMonth);
        rangeStart = addDays(firstOfMonth, -startOffset);
        rangeEnd = addDays(lastOfMonth, endOffset);
    }

    const totalDays = diffDays(rangeStart, rangeEnd) + 1;
    const days: CalendarDayCell[] = [];
    const weeks: CalendarDayCell[][] = [];

    for (let i = 0; i < totalDays; i++) {
        const dateStr = addDays(rangeStart, i);
        const dt = parseIsoDateUtc(dateStr);
        const dow = dt.getUTCDay();
        const cell: CalendarDayCell = {
            date: dateStr,
            dayOfMonth: dt.getUTCDate(),
            inCurrentMonth: dt.getUTCFullYear() === anchorYear && dt.getUTCMonth() === anchorMonth,
            isToday: safeToday !== '' && dateStr === safeToday,
            isWeekend: dow === 0 || dow === 6,
        };
        days.push(cell);
        const weekIdx = Math.floor(i / 7);
        if (!weeks[weekIdx]) weeks[weekIdx] = [];
        weeks[weekIdx].push(cell);
    }

    return {
        view,
        anchorDate: safeAnchor,
        rangeStart,
        rangeEnd,
        weeks,
        days,
    };
}

export function normalizeIssueDateRange(issue: Pick<CalendarIssueDto, 'start_date' | 'due_date'>): DateRange | null {
    const start = isValidIsoDate(issue.start_date) ? issue.start_date.slice(0, 10) : null;
    const end = isValidIsoDate(issue.due_date) ? issue.due_date.slice(0, 10) : null;
    if (start && end) {
        return start <= end ? { start, end } : { start: end, end: start };
    }
    if (start) return { start, end: start };
    if (end) return { start: end, end };
    return null;
}

export function mapSprintRange(sprint: Pick<CalendarSprintDto, 'start_date' | 'end_date'>): DateRange | null {
    const start = isValidIsoDate(sprint.start_date) ? sprint.start_date.slice(0, 10) : null;
    const end = isValidIsoDate(sprint.end_date) ? sprint.end_date.slice(0, 10) : null;
    if (start && end) {
        return start <= end ? { start, end } : { start: end, end: start };
    }
    if (start) return { start, end: start };
    if (end) return { start: end, end };
    return null;
}

export function getReleaseMilestoneDate(
    release: Pick<CalendarReleaseDto, 'start_date' | 'release_date'>,
): string | null {
    if (isValidIsoDate(release.release_date)) return release.release_date.slice(0, 10);
    if (isValidIsoDate(release.start_date)) return release.start_date.slice(0, 10);
    return null;
}

export function mapReleaseRange(release: Pick<CalendarReleaseDto, 'start_date' | 'release_date'>): DateRange | null {
    const start = isValidIsoDate(release.start_date) ? release.start_date.slice(0, 10) : null;
    const end = isValidIsoDate(release.release_date) ? release.release_date.slice(0, 10) : null;
    if (start && end) {
        return start <= end ? { start, end } : { start: end, end: start };
    }
    if (end) return { start: end, end };
    if (start) return { start, end: start };
    return null;
}

export function clipRangeToWeek(
    startDate: string,
    endDate: string,
    weekDays: CalendarDayCell[],
): { startCol: number; spanCols: number; startsBeforeWeek: boolean; endsAfterWeek: boolean } | null {
    if (weekDays.length === 0) return null;
    const weekStart = weekDays[0].date;
    const weekEnd = weekDays[weekDays.length - 1].date;
    if (endDate < weekStart || startDate > weekEnd) {
        return null;
    }
    const clampedStart = startDate < weekStart ? weekStart : startDate;
    const clampedEnd = endDate > weekEnd ? weekEnd : endDate;
    const startCol = Math.max(0, diffDays(weekStart, clampedStart));
    const spanCols = Math.max(1, diffDays(clampedStart, clampedEnd) + 1);
    return {
        startCol,
        spanCols,
        startsBeforeWeek: startDate < weekStart,
        endsAfterWeek: endDate > weekEnd,
    };
}

export function layoutWeekSegments<T>(
    items: T[],
    getRange: (item: T) => DateRange | null,
    weeks: CalendarDayCell[][],
): WeekSpanSegment<T>[][] {
    return weeks.map((weekDays, weekIndex) => {
        const raw: Omit<WeekSpanSegment<T>, 'lane'>[] = [];
        for (const item of items) {
            const range = getRange(item);
            if (!range) continue;
            const clipped = clipRangeToWeek(range.start, range.end, weekDays);
            if (!clipped) continue;
            raw.push({
                item,
                weekIndex,
                sourceDate: weekDays[clipped.startCol].date,
                ...clipped,
            });
        }

        raw.sort((a, b) => a.startCol - b.startCol || b.spanCols - a.spanCols);

        const laneEndCols: number[] = [];
        const placed: WeekSpanSegment<T>[] = [];
        for (const seg of raw) {
            const segEnd = seg.startCol + seg.spanCols - 1;
            let assignedLane = laneEndCols.findIndex((endCol) => endCol < seg.startCol);
            if (assignedLane === -1) {
                assignedLane = laneEndCols.length;
                laneEndCols.push(segEnd);
            } else {
                laneEndCols[assignedLane] = segEnd;
            }
            placed.push({ ...seg, lane: assignedLane });
        }

        return placed;
    });
}

export function resizeIssueDates(
    issue: Pick<CalendarIssueDto, 'start_date' | 'due_date'>,
    edge: 'start' | 'end',
    target: string,
): DroppedIssueDates {
    const start = issue.start_date ?? issue.due_date ?? target;
    const due = issue.due_date ?? start;
    return edge === 'start'
        ? { start_date: target > due ? due : target, due_date: due }
        : { start_date: start, due_date: target < start ? start : target };
}

export function computeDroppedIssueDates(
    issue: Pick<CalendarIssueDto, 'start_date' | 'due_date'>,
    targetDate: string,
    dragSourceDate?: string,
): DroppedIssueDates {
    const start = isValidIsoDate(issue.start_date) ? issue.start_date.slice(0, 10) : null;
    const due = isValidIsoDate(issue.due_date) ? issue.due_date.slice(0, 10) : null;

    if (start && due) {
        if (dragSourceDate && isValidIsoDate(dragSourceDate)) {
            const delta = diffDays(dragSourceDate.slice(0, 10), targetDate);
            return {
                start_date: addDays(start, delta),
                due_date: addDays(due, delta),
            };
        }
        const duration = Math.max(0, diffDays(start, due));
        return {
            start_date: targetDate,
            due_date: addDays(targetDate, duration),
        };
    }

    if (due) {
        return { start_date: null, due_date: targetDate };
    }

    if (start) {
        return { start_date: targetDate, due_date: null };
    }

    return { start_date: targetDate, due_date: targetDate };
}

function encodeIdOrNoneList(values: (number | 'none')[]): string {
    return values.map((v) => String(v)).join(',');
}

function parseIdOrNoneParam(raw: string | null): (number | 'none')[] {
    if (!raw) return [];
    const out: (number | 'none')[] = [];
    for (const part of raw.split(',')) {
        const trimmed = part.trim();
        if (!trimmed) continue;
        if (trimmed === 'none' || trimmed === 'unassigned') {
            if (!out.includes('none')) out.push('none');
        } else {
            const num = Number(trimmed);
            if (Number.isInteger(num) && num > 0 && !out.includes(num)) out.push(num);
        }
    }
    return out;
}

function parseNumberListParam(raw: string | null): number[] {
    if (!raw) return [];
    const out: number[] = [];
    for (const part of raw.split(',')) {
        const num = Number(part.trim());
        if (Number.isInteger(num) && num > 0 && !out.includes(num)) out.push(num);
    }
    return out;
}

export function filtersToQueryParams(filters: BoardFilters): Record<string, string> {
    const params: Record<string, string> = {};
    if (filters.text.trim() !== '') params.q = filters.text.trim();
    if (filters.assigneeIds.length > 0) params.assignee = encodeIdOrNoneList(filters.assigneeIds);
    if (filters.typeIds.length > 0) params.type = filters.typeIds.join(',');
    if (filters.priorityIds.length > 0) params.priority = filters.priorityIds.join(',');
    if (filters.labelIds.length > 0) params.label = filters.labelIds.join(',');
    if (filters.epicIds.length > 0) params.epic = encodeIdOrNoneList(filters.epicIds);
    if (filters.statusIds.length > 0) params.status = filters.statusIds.join(',');
    return params;
}

const FILTER_QUERY_KEYS = ['q', 'assignee', 'type', 'priority', 'label', 'epic', 'status'] as const;

export function hasCalendarFilterInQuery(search: string): boolean {
    const sp = new URLSearchParams(search.startsWith('?') ? search.slice(1) : search);
    return FILTER_QUERY_KEYS.some((k) => {
        const val = sp.get(k);
        return val !== null && val.trim() !== '';
    });
}

export function queryParamsToFilters(search: string): Partial<BoardFilters> {
    const sp = new URLSearchParams(search.startsWith('?') ? search.slice(1) : search);
    const out: Partial<BoardFilters> = {};
    const q = sp.get('q');
    if (q !== null) out.text = q;
    const assignee = parseIdOrNoneParam(sp.get('assignee'));
    if (sp.has('assignee')) out.assigneeIds = assignee;
    const type = parseNumberListParam(sp.get('type'));
    if (sp.has('type')) out.typeIds = type;
    const priority = parseNumberListParam(sp.get('priority'));
    if (sp.has('priority')) out.priorityIds = priority;
    const label = parseNumberListParam(sp.get('label'));
    if (sp.has('label')) out.labelIds = label;
    const epic = parseIdOrNoneParam(sp.get('epic'));
    if (sp.has('epic')) out.epicIds = epic;
    const status = parseNumberListParam(sp.get('status'));
    if (sp.has('status')) out.statusIds = status;
    return out;
}

export function matchesCalendarFilters(issue: CalendarIssueDto, filters: BoardFilters): boolean {
    const text = filters.text.trim().toLowerCase();
    if (text && !issue.key.toLowerCase().includes(text) && !issue.summary.toLowerCase().includes(text)) {
        return false;
    }
    if (filters.assigneeIds.length > 0 && !filters.assigneeIds.includes(issue.assignee_id ?? 'none')) {
        return false;
    }
    if (filters.typeIds.length > 0 && !filters.typeIds.includes(issue.issue_type_id)) {
        return false;
    }
    if (filters.priorityIds.length > 0 && !filters.priorityIds.includes(issue.priority_id)) {
        return false;
    }
    if (filters.labelIds.length > 0 && !issue.labels.some((l) => filters.labelIds.includes(l.id))) {
        return false;
    }
    if (filters.epicIds.length > 0 && !filters.epicIds.includes(issue.epic_id ?? 'none')) {
        return false;
    }
    if (filters.statusIds.length > 0 && !filters.statusIds.includes(issue.status_id)) {
        return false;
    }
    return true;
}

export function computeDueBucket(dueDate: string | null, today: string): DueDateBucket {
    if (!dueDate || !isValidIsoDate(dueDate)) return 'no_due_date';
    const d = dueDate.slice(0, 10);
    const delta = diffDays(today.slice(0, 10), d);
    if (delta < 0) return 'overdue';
    if (delta === 0) return 'today';
    if (delta <= 7) return 'this_week';
    return 'later';
}

/**
 * Puts segments of different kinds into shared lanes, first come first served, so a lane left
 * free by one kind is used by the next.
 */
export function packWeekLanes<T>(segments: WeekSpanSegment<T>[]): WeekSpanSegment<T>[][] {
    const lanes: WeekSpanSegment<T>[][] = [];
    for (const segment of segments) {
        const end = segment.startCol + segment.spanCols;
        let lane = lanes.findIndex((placed) =>
            placed.every((other) => other.startCol + other.spanCols <= segment.startCol || other.startCol >= end),
        );
        if (lane === -1) lane = lanes.push([]) - 1;
        lanes[lane].push({ ...segment, lane });
    }
    return lanes;
}

/**
 * Keeps the lanes that fit. In the last one, a day with more bars below shows a "+N more" line
 * instead of its bar; other days keep theirs.
 */
export function fitWeekLanes<T>(
    lanes: WeekSpanSegment<T>[][],
    capacity: number,
    dayCount: number,
): { visible: WeekSpanSegment<T>[][]; hiddenByDay: number[] } {
    const hiddenByDay = Array.from({ length: dayCount }, () => 0);
    if (lanes.length <= capacity) return { visible: lanes, hiddenByDay };
    const daysOf = (segment: WeekSpanSegment<T>) =>
        Array.from({ length: segment.spanCols }, (_, offset) => segment.startCol + offset);
    const hide = (segment: WeekSpanSegment<T>) => {
        for (const day of daysOf(segment)) hiddenByDay[day] += 1;
    };
    const last = Math.max(0, capacity - 1);
    lanes
        .slice(last + 1)
        .flat()
        .forEach(hide);
    const crowded = hiddenByDay.map((count) => count > 0);
    const [kept, folded] = [true, false].map((keep) =>
        lanes[last].filter((segment) => !daysOf(segment).some((day) => crowded[day]) === keep),
    );
    folded.forEach(hide);
    return { visible: [...lanes.slice(0, last), kept], hiddenByDay };
}

/** Whether every day of the range is a Saturday or Sunday, so a five-day calendar never shows it. */
export function isWeekendOnly(range: DateRange): boolean {
    return getMondayOffset(range.start) >= 5 && diffDays(range.start, range.end) <= 6 - getMondayOffset(range.start);
}
