import type { FormulaFormat, FormulaValue, RollupColumnConfig, RollupScope, TableIssueRowDto } from '../../types/views';

export function buildChildIndex(issues: TableIssueRowDto[]): Map<number, TableIssueRowDto[]> {
    const index = new Map<number, TableIssueRowDto[]>();
    const seenByParent = new Map<number, Set<number>>();

    const addChild = (parentId: number | null | undefined, child: TableIssueRowDto) => {
        if (!parentId || parentId === child.id) return;
        let seen = seenByParent.get(parentId);
        if (!seen) {
            seen = new Set<number>();
            seenByParent.set(parentId, seen);
        }
        if (seen.has(child.id)) return;
        seen.add(child.id);

        let list = index.get(parentId);
        if (!list) {
            list = [];
            index.set(parentId, list);
        }
        list.push(child);
    };

    for (const issue of issues) {
        addChild(issue.parent_id, issue);
        addChild(issue.epic_id, issue);
    }

    return index;
}

export function collectDescendants(
    parentId: number,
    childIndex: Map<number, TableIssueRowDto[]>,
    scope: RollupScope,
): TableIssueRowDto[] {
    const direct = childIndex.get(parentId);
    if (!direct || direct.length === 0) return [];

    if (scope === 'direct') {
        return direct.filter((c) => c.id !== parentId);
    }

    const visited = new Set<number>([parentId]);
    const result: TableIssueRowDto[] = [];
    const queue: TableIssueRowDto[] = [...direct];

    while (queue.length > 0) {
        const current = queue.shift()!;
        if (visited.has(current.id)) continue;
        visited.add(current.id);
        result.push(current);

        const nextChildren = childIndex.get(current.id);
        if (nextChildren) {
            for (const child of nextChildren) {
                if (!visited.has(child.id)) {
                    queue.push(child);
                }
            }
        }
    }

    return result;
}

export function extractRollupFieldValue(issue: TableIssueRowDto, sourceField: string): number | string | null {
    switch (sourceField) {
        case 'story_points':
            return issue.story_points ?? null;
        case 'original_estimate_minutes':
            return issue.original_estimate_minutes ?? null;
        case 'remaining_estimate_minutes':
            return issue.remaining_estimate_minutes ?? null;
        case 'time_spent_minutes':
            return issue.time_spent_minutes ?? 0;
        case 'due_date':
            return issue.due_date ?? null;
        case 'start_date':
            return issue.start_date ?? null;
        case 'status':
            return issue.status?.category ?? null;
        default:
            break;
    }

    if (sourceField.startsWith('cf_')) {
        const raw = issue.custom_fields?.[sourceField];
        if (raw === null || raw === undefined || raw === '') return null;
        if (typeof raw === 'number') return Number.isFinite(raw) ? raw : null;
        if (typeof raw === 'string') {
            const trimmed = raw.trim();
            if (!trimmed) return null;
            if (/^\d{4}-\d{2}-\d{2}/.test(trimmed)) return trimmed;
            const n = Number(trimmed);
            return Number.isFinite(n) ? n : trimmed;
        }
    }

    return null;
}

export function computeRollupValue(
    parentIssue: TableIssueRowDto,
    config: RollupColumnConfig,
    childIndex: Map<number, TableIssueRowDto[]>,
): FormulaValue {
    const descendants = collectDescendants(parentIssue.id, childIndex, config.scope);

    if (config.aggregation === 'count') {
        return descendants.length;
    }

    if (config.aggregation === 'percent_done') {
        if (descendants.length === 0) return null;
        let doneCount = 0;
        for (const child of descendants) {
            if (child.status?.category === 'done') {
                doneCount += 1;
            }
        }
        return Math.round((doneCount / descendants.length) * 1000) / 10;
    }

    const isDateField = config.source_field === 'due_date' || config.source_field === 'start_date';
    if (isDateField && (config.aggregation === 'min' || config.aggregation === 'max')) {
        const dates: string[] = [];
        for (const child of descendants) {
            const val = extractRollupFieldValue(child, config.source_field);
            if (typeof val === 'string' && val.length > 0) {
                dates.push(val);
            }
        }
        if (dates.length === 0) return null;
        dates.sort();
        return config.aggregation === 'min' ? dates[0] : dates[dates.length - 1];
    }

    const numbers: number[] = [];
    for (const child of descendants) {
        const val = extractRollupFieldValue(child, config.source_field);
        if (typeof val === 'number' && Number.isFinite(val)) {
            numbers.push(val);
        } else if (typeof val === 'string') {
            const n = Number(val);
            if (Number.isFinite(n)) numbers.push(n);
        }
    }

    if (numbers.length === 0) return null;

    switch (config.aggregation) {
        case 'sum':
            return numbers.reduce((acc, n) => acc + n, 0);
        case 'avg':
            return numbers.reduce((acc, n) => acc + n, 0) / numbers.length;
        case 'min':
            return Math.min(...numbers);
        case 'max':
            return Math.max(...numbers);
        default:
            return null;
    }
}

export function computeAllRollups(
    issues: TableIssueRowDto[],
    rollupColumns: RollupColumnConfig[],
): Map<number, Record<string, FormulaValue>> {
    const map = new Map<number, Record<string, FormulaValue>>();
    if (rollupColumns.length === 0) return map;

    const childIndex = buildChildIndex(issues);
    for (const issue of issues) {
        const record: Record<string, FormulaValue> = {};
        for (const col of rollupColumns) {
            record[col.key] = computeRollupValue(issue, col, childIndex);
        }
        map.set(issue.id, record);
    }
    return map;
}

export function formatRollupValue(value: FormulaValue, config: RollupColumnConfig): string {
    if (value === null || value === undefined || value === '') return '—';
    const format: FormulaFormat =
        config.format ??
        (config.aggregation === 'percent_done'
            ? 'percent'
            : config.source_field === 'due_date' || config.source_field === 'start_date'
              ? 'date'
              : 'number');

    if (format === 'percent') {
        const n = typeof value === 'number' ? value : Number(value);
        return Number.isFinite(n) ? `${Math.round(n * 10) / 10}%` : '—';
    }
    if (format === 'currency') {
        const n = typeof value === 'number' ? value : Number(value);
        return Number.isFinite(n)
            ? `$${n.toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`
            : '—';
    }
    if (format === 'number' && typeof value === 'number') {
        return Number.isInteger(value) ? String(value) : String(Math.round(value * 100) / 100);
    }
    return String(value);
}
