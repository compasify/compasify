import type { TableColumnConfig } from '@/types/views';

export function readColumnLayout(config: TableColumnConfig[] = []) {
    const ordered = Array.isArray(config) ? [...config].sort((a, b) => a.order - b.order) : [];
    const sizing: Record<string, number> = {};
    let legacyKeyWidth: number | null = null;
    let legacyKeyPinned: 'left' | 'right' | null = null;
    let hasSummary = false;

    for (const column of ordered) {
        if (column.key === 'key') {
            if (column.width && Number.isFinite(column.width)) legacyKeyWidth = column.width;
            if (column.pinned === 'left' || column.pinned === 'right') legacyKeyPinned = column.pinned;
            continue;
        }
        if (column.key === 'summary') hasSummary = true;
        if (column.width && Number.isFinite(column.width)) sizing[column.key] = column.width;
    }

    if (legacyKeyWidth !== null && sizing.summary !== undefined) {
        sizing.summary = Math.min(800, legacyKeyWidth + sizing.summary);
    }

    const order: string[] = [];
    for (const column of ordered) {
        if (column.key === 'key') {
            if (!hasSummary && !order.includes('summary')) order.push('summary');
            continue;
        }
        if (!order.includes(column.key)) order.push(column.key);
    }

    const start = ordered
        .filter((column) => column.key !== 'key' && column.pinned === 'left')
        .map((column) => column.key);
    const end = ordered
        .filter((column) => column.key !== 'key' && column.pinned === 'right')
        .map((column) => column.key);

    if (legacyKeyPinned === 'left' && !start.includes('summary') && !end.includes('summary')) {
        start.unshift('summary');
    }

    return {
        order,
        sizing,
        pinning: {
            start,
            end,
        },
    };
}

export function swapColumns(ids: string[], first: string, second: string) {
    return ids.map((id) => (id === first ? second : id === second ? first : id));
}
