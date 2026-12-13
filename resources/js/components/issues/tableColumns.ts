import type { TableColumnConfig } from '@/types/views';

export function readColumnLayout(config: TableColumnConfig[] = []) {
    const ordered = Array.isArray(config) ? [...config].sort((a, b) => a.order - b.order) : [];
    const sizing: Record<string, number> = {};
    for (const column of ordered) {
        if (column.width && Number.isFinite(column.width)) sizing[column.key] = column.width;
    }
    return {
        order: ordered.map((column) => column.key),
        sizing,
        pinning: {
            start: ordered.filter((column) => column.pinned === 'left').map((column) => column.key),
            end: ordered.filter((column) => column.pinned === 'right').map((column) => column.key),
        },
    };
}

export function swapColumns(ids: string[], first: string, second: string) {
    return ids.map((id) => (id === first ? second : id === second ? first : id));
}
