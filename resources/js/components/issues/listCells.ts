import type { UserSummary } from '@/types/auth';
import type { SprintDto } from '@/types/board';
import type { PriorityDto } from '@/types/issue';
import type { TeamDto } from '@/types/org';
import type { TableIssueRowDto } from '@/types/views';

export type ListColumn =
    | 'summary'
    | 'priority_id'
    | 'assignee_id'
    | 'sprint_id'
    | 'team_id'
    | 'story_points'
    | 'start_date'
    | 'due_date';
export type ListRowOccurrence = { groupKey: string; issue: TableIssueRowDto };
export type CellAddress = { id: number; groupKey: string; column: ListColumn };
export type CellRange = { anchor: CellAddress; end: CellAddress };
export type ListRowPatch = {
    row: TableIssueRowDto;
    patch: Record<string, unknown>;
    display: Partial<TableIssueRowDto>;
};

export function isListColumn(id: string): id is ListColumn {
    return [
        'summary',
        'priority_id',
        'assignee_id',
        'sprint_id',
        'team_id',
        'story_points',
        'start_date',
        'due_date',
    ].includes(id);
}

export function listCellRange(rows: ListRowOccurrence[], columns: ListColumn[], range: CellRange) {
    const anchorRow = rows.findIndex(
        ({ issue, groupKey }) => issue.id === range.anchor.id && groupKey === range.anchor.groupKey,
    );
    const endRow = rows.findIndex(
        ({ issue, groupKey }) => issue.id === range.end.id && groupKey === range.end.groupKey,
    );
    const anchorColumn = columns.indexOf(range.anchor.column);
    const endColumn = columns.indexOf(range.end.column);
    if (Math.min(anchorRow, endRow, anchorColumn, endColumn) < 0) return null;
    const firstRow = Math.min(anchorRow, endRow);
    const firstColumn = Math.min(anchorColumn, endColumn);
    return {
        firstRow,
        firstColumn,
        rows: rows.slice(firstRow, Math.max(anchorRow, endRow) + 1),
        columns: columns.slice(firstColumn, Math.max(anchorColumn, endColumn) + 1),
    };
}

export function visibleListIssues(rows: ListRowOccurrence[]): TableIssueRowDto[] {
    return [...new Map(rows.map(({ issue }) => [issue.id, issue])).values()];
}

export function listCellValue(row: TableIssueRowDto, column: ListColumn): string {
    if (column === 'priority_id') return row.priority.name;
    if (column === 'assignee_id') return row.assignee?.email || row.assignee?.name || '';
    if (column === 'sprint_id') return row.sprint?.name || '';
    if (column === 'team_id') return row.team?.name || '';
    return String(row[column] ?? '');
}

export function copyListCells(rows: TableIssueRowDto[], columns: ListColumn[]) {
    return rows
        .map((row) =>
            columns
                .map((column) => {
                    const value = listCellValue(row, column);
                    return /[\t\n\r"]/.test(value) ? `"${value.replaceAll('"', '""')}"` : value;
                })
                .join('\t'),
        )
        .join('\n');
}

export function readListCells(text: string): string[][] | null {
    const data: string[][] = [[]];
    const input = text.replace(/\r\n?/g, '\n');
    let value = '';
    let quoted = false;
    let closed = false;
    for (let index = 0; index < input.length; index++) {
        const char = input[index];
        if (quoted) {
            if (char === '"' && input[index + 1] === '"') {
                value += '"';
                index++;
            } else if (char === '"') {
                quoted = false;
                closed = true;
            } else value += char;
        } else if (char === '\t' || char === '\n') {
            data[data.length - 1].push(value);
            if (char === '\n' && index === input.length - 1) return data;
            if (char === '\n') data.push([]);
            value = '';
            closed = false;
        } else if (closed) return null;
        else if (char === '"' && value === '') quoted = true;
        else value += char;
    }
    if (quoted) return null;
    data[data.length - 1].push(value);
    return data;
}

export function buildListPatches({
    data,
    rows,
    originalRows,
    keepUnchanged,
    appliedValues,
    columns,
    priorities,
    users,
    sprints = [],
    teams = [],
    canAssign,
}: {
    data: string[][];
    rows: TableIssueRowDto[];
    originalRows: TableIssueRowDto[];
    keepUnchanged: boolean;
    appliedValues?: ReadonlyMap<number, string[]>;
    columns: ListColumn[];
    priorities: PriorityDto[];
    users: UserSummary[];
    sprints?: SprintDto[];
    teams?: TeamDto[];
    canAssign: boolean;
}): ListRowPatch[] | { row?: number; column?: ListColumn; duplicate?: true } {
    if (data.length > rows.length) return {};
    const result: ListRowPatch[] = [];
    const issueIds = new Set<number>();
    for (const [index, values] of data.entries()) {
        if (values.length > columns.length) return { row: index };
        const row = rows[index];
        if (issueIds.has(row.id)) return { row: index, duplicate: true };
        issueIds.add(row.id);
        const original = originalRows[index];
        const patch: Record<string, unknown> = {};
        const display: Partial<TableIssueRowDto> = {};
        for (const [columnIndex, raw] of values.entries()) {
            const column = columns[columnIndex];
            if (raw === appliedValues?.get(row.id)?.[columnIndex]) continue;
            if (keepUnchanged && raw === listCellValue(original, column)) continue;
            const error = { row: index, column };
            const value = raw.trim();
            if (column === 'summary') {
                if (!value || Array.from(value).length > 500) return error;
                if (value !== row.summary) display.summary = patch.summary = value;
            } else if (column === 'priority_id') {
                const priority = priorities.find((item) => item.name.toLowerCase() === value.toLowerCase());
                if (!priority) return error;
                if (priority.id === row.priority_id) continue;
                display.priority_id = patch.priority_id = priority.id;
                display.priority = priority;
            } else if (column === 'assignee_id') {
                const matching = users.filter((item) => item.email?.toLowerCase() === value.toLowerCase());
                const candidates = matching.length
                    ? matching
                    : users.filter((item) => item.name.toLowerCase() === value.toLowerCase());
                if (value && candidates.length !== 1) return error;
                const assignee = value ? candidates[0] : null;
                if ((assignee?.id ?? null) === row.assignee_id) continue;
                if (!canAssign) return error;
                display.assignee_id = patch.assignee_id = assignee?.id ?? null;
                display.assignee = assignee;
            } else if (column === 'sprint_id') {
                const sprint = value ? sprints.find((item) => item.name.toLowerCase() === value.toLowerCase()) : null;
                if (value && !sprint) return error;
                if ((sprint?.id ?? null) === row.sprint_id) continue;
                display.sprint_id = patch.sprint_id = sprint?.id ?? null;
                display.sprint = sprint ?? null;
            } else if (column === 'team_id') {
                const team = value ? teams.find((item) => item.name.toLowerCase() === value.toLowerCase()) : null;
                if (value && !team) return error;
                if ((team?.id ?? null) === row.team_id) continue;
                display.team_id = patch.team_id = team?.id ?? null;
                display.team = team ?? null;
            } else if (column === 'story_points') {
                const points = value === '' ? null : Number(value);
                if (points !== null && (!Number.isFinite(points) || points < 0)) return error;
                if (points !== row.story_points) display.story_points = patch.story_points = points;
            } else {
                const time = Date.parse(`${value}T00:00:00Z`);
                if (value && (!Number.isFinite(time) || new Date(time).toISOString().slice(0, 10) !== value))
                    return error;
                const date = value || null;
                if (date !== row[column]) display[column] = patch[column] = date;
            }
        }
        if ('start_date' in patch || 'due_date' in patch) {
            const next = { ...row, ...display };
            if (next.start_date && next.due_date && next.start_date > next.due_date)
                return { row: index, column: 'due_date' };
            patch.expected_start_date = original.start_date;
            patch.expected_due_date = original.due_date;
        }
        if (Object.keys(patch).length) result.push({ row, patch, display });
    }
    return result;
}
