import type { TableIssueRowDto } from '@/types/views';

/** Puts freshly loaded rows into the list. Rows with an unsaved edit keep what the person sees. */
export function mergeTableRows(
    current: TableIssueRowDto[],
    fresh: TableIssueRowDto[],
    beingEdited: ReadonlySet<number>,
): TableIssueRowDto[] {
    const freshById = new Map(fresh.map((row) => [row.id, row]));
    const merged = current.map((row) => {
        const update = freshById.get(row.id);
        freshById.delete(row.id);
        return update && !beingEdited.has(row.id) ? update : row;
    });
    return [...merged, ...freshById.values()];
}

/** Drops rows that left the list and follows the order the server sent. */
export function keepListedRows(current: TableIssueRowDto[], listedIds: ReadonlySet<number>): TableIssueRowDto[] {
    const byId = new Map(current.map((row) => [row.id, row]));
    return [...listedIds].flatMap((id) => byId.get(id) ?? []);
}
