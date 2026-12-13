import type { FlatTableItem, TableGroupHeaderItem, TableRowItem } from '@/lib/views/tableGrouping';

type TreeRow = TableRowItem & { depth: number; toggleKey: string | null };

export function buildTableHierarchy(items: FlatTableItem[], collapsed: ReadonlySet<string>) {
    const result: (TableGroupHeaderItem | TreeRow)[] = [];
    let group: TableRowItem[] = [];

    function appendGroup() {
        if (!group.length) return;
        const ids = new Set(group.map(({ issue }) => issue.id));
        const children = new Map<number, TableRowItem[]>();
        const roots: TableRowItem[] = [];
        for (const row of group) {
            const parent = row.issue.parent_id ?? row.issue.epic_id;
            if (parent === null || parent === row.issue.id || !ids.has(parent)) {
                roots.push(row);
                continue;
            }
            const siblings = children.get(parent) ?? [];
            siblings.push(row);
            children.set(parent, siblings);
        }

        const stack = roots.reverse().map((row) => ({ row, depth: 0, hidden: false }));
        while (stack.length) {
            const { row, depth, hidden } = stack.pop()!;
            ids.delete(row.issue.id);
            const nested = children.get(row.issue.id);
            const toggleKey = nested ? `${row.groupKey}:${row.issue.id}` : null;
            if (!hidden) result.push({ ...row, depth, toggleKey });
            if (!nested || !toggleKey) continue;
            const hideChildren = hidden || collapsed.has(toggleKey);
            for (let i = nested.length - 1; i >= 0; i--) {
                stack.push({ row: nested[i], depth: depth + 1, hidden: hideChildren });
            }
        }
        // A cycle has no root. Keep its rows accessible in their original sort order.
        if (ids.size) {
            for (const row of group) {
                if (ids.has(row.issue.id)) result.push({ ...row, depth: 0, toggleKey: null });
            }
        }
        group = [];
    }

    for (const item of items) {
        if (item.kind === 'row') group.push(item);
        else {
            appendGroup();
            result.push(item);
        }
    }
    appendGroup();
    return result;
}
