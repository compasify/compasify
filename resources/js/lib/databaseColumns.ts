import type { DatabaseColumnDef, DatabaseColumnType } from '@/components/docs/InlineDatabaseView';

/** A new column's id: readable, and never one that was used before. */
export function newColumnId(name: string): string {
    const slug = name
        .normalize('NFD')
        .replace(/[\u0300-\u036f]/g, '')
        .replace(/đ/gi, 'd')
        .toLowerCase()
        .replace(/[^a-z0-9]+/g, '_')
        .replace(/^_+|_+$/g, '')
        .slice(0, 40);
    return `${slug || 'col'}_${Date.now().toString(36).slice(-6)}`;
}

/** The columns with one renamed; formulas name columns, so they follow. */
export function renameColumn(columns: DatabaseColumnDef[], id: string, name: string): DatabaseColumnDef[] {
    const old = columns.find((c) => c.id === id)?.name;
    if (old === undefined || old === name) return columns;
    return columns.map((column) => {
        const next = column.id === id ? { ...column, name } : column;
        if (!next.expression) return next;
        const expression = next.expression.replace(/\{([^}]*)\}/g, (whole, used: string) =>
            used.trim().toLowerCase() === old.toLowerCase() ? `{${name}}` : whole,
        );
        return { ...next, expression };
    });
}

/** The columns with one moved a step left (-1) or right (1). */
export function moveColumn(columns: DatabaseColumnDef[], id: string, by: -1 | 1): DatabaseColumnDef[] {
    const from = columns.findIndex((c) => c.id === id);
    const to = from + by;
    if (from < 0 || to < 0 || to >= columns.length) return columns;
    const next = [...columns];
    [next[from], next[to]] = [next[to], next[from]];
    return next;
}

export interface OptionDraft {
    /** The option this one was before editing, or null for a new one. */
    was: string | null;
    name: string;
}

/** The options to save, and which old names became which new ones. */
export function optionChanges(drafts: OptionDraft[]): { options: string[]; renames: Record<string, string> } {
    const named = drafts.map((d) => ({ ...d, name: d.name.trim() })).filter((d) => d.name);
    return {
        options: [...new Set(named.map((d) => d.name))],
        renames: Object.fromEntries(named.flatMap((d) => (d.was && d.was !== d.name ? [[d.was, d.name]] : []))),
    };
}

/** The column that names a row. */
export function titleColumn(columns: DatabaseColumnDef[]): DatabaseColumnDef | null {
    return columns.find((c) => c.type === 'text') ?? columns[0] ?? null;
}

export const hasOptions = (type: DatabaseColumnType) => type === 'select' || type === 'status';
