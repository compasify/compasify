import { useRef, useState } from 'react';
import { useProjectViewPreferences } from '@/hooks/useProjectPreferences';
import type {
    AvailableTransitionDto,
    BoardIssueDto,
    BoardPermissions,
    BoardSwimlaneBy,
    ExtendedBoardCardLayout,
} from '@/types/board';
import type { VersionSelection } from './VersionFilter';

export function canQuickCreateInBucket(
    permissions: Pick<BoardPermissions, 'canCreate' | 'canManageSprints'>,
    sprintId: number | null,
) {
    return permissions.canCreate && (sprintId === null || permissions.canManageSprints);
}

export function typesForCreationLane<T extends { id: number }>(types: T[], laneTypeId?: number): T[] {
    return laneTypeId === undefined ? types : types.filter((type) => type.id === laneTypeId);
}

export function resolveBoardTransition(
    issue: Pick<BoardIssueDto, 'status_id' | 'available_transitions'>,
    statusId: number,
) {
    let specific: AvailableTransitionDto | undefined;
    let global: AvailableTransitionDto | undefined;
    for (const transition of issue.available_transitions) {
        if (transition.to_status_id !== statusId) continue;
        if (transition.from_status_id === issue.status_id && (!specific || transition.id < specific.id))
            specific = transition;
        if (transition.from_status_id === null && (!global || transition.id < global.id)) global = transition;
    }
    return specific ?? global;
}

const defaultPresetJql = new Map([
    ['only_my_issues', 'assignee = currentUser()'],
    ['recently_updated', 'updated >= -24h'],
    ['blocked', 'issueLinkType = "is blocked by"'],
]);

export function quickFilterJqlMode(draft: {
    originalSpec?: Record<string, unknown>;
    preset: string;
    priority: string;
    text: string;
    jql: string;
}) {
    const original = draft.originalSpec;
    const originalPreset = typeof original?.preset === 'string' ? original.preset : 'custom';
    const originalPriority = typeof original?.priority === 'string' ? original.priority : '';
    const originalText = typeof original?.text === 'string' ? original.text : '';
    const ruleChanged =
        draft.preset !== originalPreset ||
        (draft.preset === 'custom' &&
            (draft.priority.trim() !== originalPriority.trim() || draft.text.trim() !== originalText.trim()));
    const jql = draft.jql.trim();
    if (!ruleChanged || !jql) return 'unchanged';
    return jql === defaultPresetJql.get(originalPreset) ? 'clear-default' : 'confirm-custom';
}

export function readWipLimits(minimum: string, maximum: string) {
    const parse = (value: string) => (value.trim() ? Number(value) : null);
    const min_wip = parse(minimum);
    const max_wip = parse(maximum);
    const invalid = (value: number | null) =>
        value !== null && (!Number.isInteger(value) || value < 0 || value > 2_147_483_647);
    if (invalid(min_wip) || invalid(max_wip) || (min_wip !== null && max_wip !== null && min_wip > max_wip))
        return null;
    return { min_wip, max_wip };
}

export function toggleColumnStatus<T extends { status_ids: number[] }>(
    columns: T[],
    columnIndex: number,
    statusId: number,
) {
    const add = !columns[columnIndex].status_ids.includes(statusId);
    return columns.map((column, index) => {
        if (index === columnIndex && add) return { ...column, status_ids: [...column.status_ids, statusId] };
        if ((add || index === columnIndex) && column.status_ids.includes(statusId)) {
            return { ...column, status_ids: column.status_ids.filter((id) => id !== statusId) };
        }
        return column;
    });
}

export function boardCreateVersions(version: VersionSelection, explicit?: number[]) {
    if (typeof version !== 'number') return explicit;
    return [...new Set([...(explicit ?? []), version])];
}

export function boardVersionSelection(
    viewVersion: VersionSelection | undefined,
    legacyVersion: VersionSelection | undefined,
    pinned: boolean,
    versions: { id: number }[],
): VersionSelection {
    const version = viewVersion ?? (pinned ? undefined : legacyVersion) ?? 'all';
    return typeof version === 'number' && !versions.some(({ id }) => id === version) ? 'all' : version;
}

export function previewBoardRank(issues: BoardIssueDto[], moved: BoardIssueDto, nextIssueId: number | null) {
    const preview = issues.filter((issue) => issue.id !== moved.id);
    const index = preview.findIndex((issue) => issue.id === nextIssueId);
    preview.splice(index < 0 ? preview.length : index, 0, moved);
    return { base: issues, issues: preview };
}

export function issuesWithRankPreview(issues: BoardIssueDto[], preview: ReturnType<typeof previewBoardRank> | null) {
    return preview?.base === issues ? preview.issues : issues;
}

export type BoardGroupBy = BoardSwimlaneBy;

export type CardField = keyof ExtendedBoardCardLayout;

export const CARD_FIELDS: CardField[] = [
    'show_key',
    'show_epic',
    'show_labels',
    'show_due_date',
    'show_priority',
    'show_story_points',
    'show_assignee',
    'show_flagged',
    'show_development',
    'show_versions',
];

export type ColumnWidthMode = 'fixed' | 'flexible';
export type BoardScrollMode = 'board' | 'column';
export type FlaggedFilter = 'any' | 'flagged' | 'unflagged';
export type BlockedFilter = 'any' | 'blocked' | 'unblocked';
export type SubtasksFilter = 'any' | 'has_subtasks' | 'is_subtask';
export type DueFilter = 'any' | 'overdue' | 'due_soon' | 'no_due_date';

export interface BoardFilters {
    text: string;
    assigneeIds: (number | 'none')[];
    typeIds: number[];
    priorityIds: number[];
    labelIds: number[];
    epicIds: (number | 'none')[];
    parentIds: (number | 'none')[];
    statusIds: number[];
    teamIds: (number | 'none')[];
    flagged: FlaggedFilter;
    blocked: BlockedFilter;
    subtasks: SubtasksFilter;
    due: DueFilter;
}

export const EMPTY_FILTERS: BoardFilters = {
    text: '',
    assigneeIds: [],
    typeIds: [],
    priorityIds: [],
    labelIds: [],
    epicIds: [],
    parentIds: [],
    statusIds: [],
    teamIds: [],
    flagged: 'any',
    blocked: 'any',
    subtasks: 'any',
    due: 'any',
};

export function countActiveFilters(f: BoardFilters): number {
    return (
        f.assigneeIds.length +
        f.typeIds.length +
        f.priorityIds.length +
        f.labelIds.length +
        f.epicIds.length +
        f.parentIds.length +
        f.statusIds.length +
        f.teamIds.length +
        (f.flagged !== 'any' ? 1 : 0) +
        (f.blocked !== 'any' ? 1 : 0) +
        (f.subtasks !== 'any' ? 1 : 0) +
        (f.due !== 'any' ? 1 : 0)
    );
}

export function hasAnyFilter(f: BoardFilters): boolean {
    return f.text.trim() !== '' || countActiveFilters(f) > 0;
}

type FilterableIssue = Pick<
    BoardIssueDto,
    | 'key'
    | 'summary'
    | 'assignee_id'
    | 'issue_type_id'
    | 'priority_id'
    | 'labels'
    | 'epic_id'
    | 'status_id'
    | 'team_id'
    | 'is_flagged'
    | 'parent_id'
    | 'status'
    | 'due_date'
> &
    Partial<Pick<BoardIssueDto, 'is_blocked' | 'subtask_count'>>;

export function matchesFilters(issue: FilterableIssue, f: BoardFilters): boolean {
    const text = f.text.trim().toLowerCase();
    if (text && !issue.key.toLowerCase().includes(text) && !issue.summary.toLowerCase().includes(text)) {
        return false;
    }
    if (f.assigneeIds.length > 0 && !f.assigneeIds.includes(issue.assignee_id ?? 'none')) return false;
    if (f.typeIds.length > 0 && !f.typeIds.includes(issue.issue_type_id)) return false;
    if (f.priorityIds.length > 0 && !f.priorityIds.includes(issue.priority_id)) return false;
    if (f.labelIds.length > 0 && !issue.labels.some((l) => f.labelIds.includes(l.id))) return false;
    if (f.epicIds.length > 0 && !f.epicIds.includes(issue.epic_id ?? 'none')) return false;
    if (f.parentIds.length > 0 && !f.parentIds.includes(issue.parent_id ?? 'none')) return false;
    if (f.statusIds.length > 0 && !f.statusIds.includes(issue.status_id)) return false;
    if (f.teamIds.length > 0 && !f.teamIds.includes(issue.team_id ?? 'none')) return false;
    if (f.flagged === 'flagged' && !issue.is_flagged) return false;
    if (f.flagged === 'unflagged' && issue.is_flagged) return false;
    if (f.blocked === 'blocked' && !issue.is_blocked) return false;
    if (f.blocked === 'unblocked' && issue.is_blocked) return false;
    if (f.subtasks === 'has_subtasks' && !issue.subtask_count) return false;
    if (f.subtasks === 'is_subtask' && issue.parent_id === null) return false;
    if (f.due !== 'any') {
        const isDone = issue.status.category === 'done';
        if (f.due === 'no_due_date') {
            if (issue.due_date !== null) return false;
        } else if (f.due === 'overdue') {
            if (isDone || !issue.due_date || daysUntil(issue.due_date) >= 0) return false;
        } else if (f.due === 'due_soon') {
            if (isDone || !issue.due_date) return false;
            const days = daysUntil(issue.due_date);
            if (days < 0 || days > 7) return false;
        }
    }
    return true;
}

export function toggleValue<T>(list: T[], value: T): T[] {
    return list.includes(value) ? list.filter((v) => v !== value) : [...list, value];
}

export interface BoardViewSettings {
    groupBy?: BoardGroupBy;
    cardLayout?: ExtendedBoardCardLayout;
    // Keyed by column name: saving board settings recreates columns with new ids.
    collapsedColumns?: string[];
    hideDoneDays?: number | null;
    columnMode?: ColumnWidthMode;
    scrollMode?: BoardScrollMode;
    compactCards?: boolean;
}

export function useBoardViewPrefs(
    projectId: number,
    boardGroupBy: BoardSwimlaneBy,
    boardLayout: ExtendedBoardCardLayout,
) {
    const { scope, settings, save } = useProjectViewPreferences(projectId, 'board');
    const identity = `${projectId}:${scope}`;
    const [draft, setDraft] = useState<{ identity: string; settings: BoardViewSettings }>();
    const pending = useRef(draft);
    const stored = draft?.identity === identity ? draft.settings : settings;

    async function change(patch: BoardViewSettings) {
        const reset = Object.keys(patch).length === 0;
        const previous = pending.current?.identity === identity ? pending.current.settings : stored;
        const settings = reset ? {} : { ...previous, ...patch };
        if (patch.cardLayout) settings.cardLayout = { ...previous.cardLayout, ...patch.cardLayout };
        const next = { identity, settings };
        pending.current = next;
        setDraft(next);
        await save(patch);
        if (pending.current === next) {
            pending.current = undefined;
            setDraft(undefined);
        }
    }

    const groupBy: BoardGroupBy =
        stored.groupBy === 'query' && boardGroupBy !== 'query' ? boardGroupBy : (stored.groupBy ?? boardGroupBy);
    const cardLayout: ExtendedBoardCardLayout = { ...boardLayout, ...stored.cardLayout };
    const collapsedColumns = stored.collapsedColumns ?? [];
    const hideDoneDays: number | null = stored.hideDoneDays ?? null;
    const columnMode: ColumnWidthMode = stored.columnMode ?? 'fixed';
    const scrollMode: BoardScrollMode = stored.scrollMode ?? 'board';
    const compactCards: boolean = stored.compactCards ?? false;

    return {
        groupBy,
        setGroupBy: (groupBy: BoardGroupBy) => void change({ groupBy }),
        cardLayout,
        setCardField: (field: CardField, enabled: boolean) => void change({ cardLayout: { [field]: enabled } }),
        collapsedColumns,
        toggleColumn: (name: string) => void change({ collapsedColumns: toggleValue(collapsedColumns, name) }),
        hideDoneDays,
        setHideDoneDays: (hideDoneDays: number | null) => void change({ hideDoneDays }),
        columnMode,
        setColumnMode: (columnMode: ColumnWidthMode) => void change({ columnMode }),
        scrollMode,
        setScrollMode: (scrollMode: BoardScrollMode) => void change({ scrollMode }),
        compactCards,
        setCompactCards: (compactCards: boolean) => void change({ compactCards }),
        reset: () => void change({}),
    };
}

export function parseIsoDate(value: string): Date {
    const [y, m, d] = value.slice(0, 10).split('-').map(Number);
    return new Date(y, (m ?? 1) - 1, d ?? 1);
}

export function formatShortDate(value: string, locale: string): string {
    return new Intl.DateTimeFormat(locale === 'vi' ? 'vi-VN' : 'en-US', {
        month: 'short',
        day: 'numeric',
        year: 'numeric',
    }).format(parseIsoDate(value));
}

const DAY_MS = 24 * 60 * 60 * 1000;

export function daysUntil(value: string): number {
    const today = new Date();
    today.setHours(0, 0, 0, 0);
    return Math.round((parseIsoDate(value).getTime() - today.getTime()) / DAY_MS);
}

export function daysSince(timestamp: string): number {
    return Math.floor((Date.now() - new Date(timestamp).getTime()) / DAY_MS);
}

export type DueState = 'overdue' | 'soon' | 'normal';

export function dueState(dueDate: string | null, isDone: boolean): DueState | null {
    if (!dueDate) return null;
    if (isDone) return 'normal';
    const days = daysUntil(dueDate);
    if (days < 0) return 'overdue';
    if (days <= 2) return 'soon';
    return 'normal';
}

export function initials(name: string): string {
    const parts = name.trim().split(/\s+/);
    const letters = parts.length > 1 ? parts[0][0] + parts[parts.length - 1][0] : name.slice(0, 2);
    return letters.toUpperCase();
}
