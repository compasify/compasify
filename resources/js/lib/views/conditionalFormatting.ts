import type {
    ConditionalFormattingRule,
    ConditionalTone,
    FormulaEvalResult,
    FormulaValue,
    TableIssueRowDto,
} from '../../types/views';

export interface ConditionalMatchStyle {
    tone: ConditionalTone;
    className: string;
    bgColor?: string | null;
    textColor?: string | null;
    ruleId: string;
}

export interface RowConditionalStyles {
    rowStyle: ConditionalMatchStyle | null;
    cellStyles: Record<string, ConditionalMatchStyle>;
}

export const CONDITIONAL_TONE_CLASSES: Record<ConditionalTone, string> = {
    danger: 'bg-rose-500/12 text-rose-700 dark:bg-rose-500/20 dark:text-rose-300',
    warning: 'bg-amber-500/12 text-amber-800 dark:bg-amber-500/20 dark:text-amber-300',
    success: 'bg-emerald-500/12 text-emerald-800 dark:bg-emerald-500/20 dark:text-emerald-300',
    info: 'bg-sky-500/12 text-sky-800 dark:bg-sky-500/20 dark:text-sky-300',
    purple: 'bg-purple-500/12 text-purple-800 dark:bg-purple-500/20 dark:text-purple-300',
    neutral: 'bg-[var(--bg-subtle)] text-[var(--text-secondary)]',
};

function sanitizeColor(color: string | null | undefined): string | null {
    if (!color) return null;
    const trimmed = color.trim();
    if (/^#[0-9a-fA-F]{3,8}$/.test(trimmed)) return trimmed;
    if (/^var\(--[a-zA-Z0-9_-]+\)$/.test(trimmed)) return trimmed;
    return null;
}

function resolveTodayIso(todayIso?: string): string {
    if (todayIso) return todayIso;
    const now = new Date();
    const y = now.getUTCFullYear();
    const m = String(now.getUTCMonth() + 1).padStart(2, '0');
    const d = String(now.getUTCDate()).padStart(2, '0');
    return `${y}-${m}-${d}`;
}

export function getRowFieldValue(
    issue: TableIssueRowDto,
    field: string,
    formulaResults?: Record<string, FormulaEvalResult>,
    rollupValues?: Record<string, FormulaValue>,
): FormulaValue {
    if (field.startsWith('formula:')) {
        const key = field.slice('formula:'.length);
        const res = formulaResults?.[key];
        return res && res.ok ? res.value : null;
    }
    if (field.startsWith('rollup:')) {
        const key = field.slice('rollup:'.length);
        return rollupValues?.[key] ?? null;
    }
    if (field.startsWith('cf_')) {
        const raw = issue.custom_fields?.[field];
        if (raw === null || raw === undefined) return null;
        if (typeof raw === 'number' || typeof raw === 'string' || typeof raw === 'boolean') return raw;
        if (Array.isArray(raw)) return raw.map(String).join(', ');
        return JSON.stringify(raw);
    }

    switch (field) {
        case 'key':
            return issue.key;
        case 'summary':
            return issue.summary;
        case 'issue_type':
        case 'issue_type_id':
            return issue.issue_type?.name ?? null;
        case 'status':
        case 'status_id':
            return issue.status?.name ?? null;
        case 'status_category':
            return issue.status?.category ?? null;
        case 'priority':
        case 'priority_id':
            return issue.priority?.name ?? null;
        case 'priority_rank':
            return issue.priority?.rank ?? null;
        case 'assignee':
        case 'assignee_id':
            return issue.assignee?.name ?? null;
        case 'team':
        case 'team_id':
            return issue.team?.name ?? null;
        case 'sprint':
        case 'sprint_id':
            return issue.sprint?.name ?? null;
        case 'story_points':
            return issue.story_points ?? null;
        case 'original_estimate_minutes':
            return issue.original_estimate_minutes ?? null;
        case 'remaining_estimate_minutes':
            return issue.remaining_estimate_minutes ?? null;
        case 'time_spent_minutes':
            return issue.time_spent_minutes ?? 0;
        case 'start_date':
            return issue.start_date ?? null;
        case 'due_date':
            return issue.due_date ?? null;
        case 'labels':
            return issue.labels && issue.labels.length > 0 ? issue.labels.map((l) => l.name).join(', ') : null;
        case 'is_flagged':
            return Boolean(issue.is_flagged);
        default:
            return null;
    }
}

function isEmptyVal(val: FormulaValue): boolean {
    return val === null || val === undefined || val === '';
}

function toComparablePair(
    actual: FormulaValue,
    target: string | number | null | undefined,
): { kind: 'number'; a: number; b: number } | { kind: 'string'; a: string; b: string } | null {
    if (actual === null || actual === undefined || target === null || target === undefined) return null;
    const na = typeof actual === 'number' ? actual : Number(actual);
    const nb = typeof target === 'number' ? target : Number(target);
    if (
        typeof actual !== 'boolean' &&
        String(actual).trim() !== '' &&
        String(target).trim() !== '' &&
        Number.isFinite(na) &&
        Number.isFinite(nb)
    ) {
        return { kind: 'number', a: na, b: nb };
    }
    return { kind: 'string', a: String(actual), b: String(target) };
}

export function evaluateConditionalRule(
    rule: ConditionalFormattingRule,
    value: FormulaValue,
    issue: TableIssueRowDto,
    todayIso?: string,
): boolean {
    if (!rule.enabled) return false;

    switch (rule.operator) {
        case 'is_empty':
            return isEmptyVal(value);
        case 'is_not_empty':
            return !isEmptyVal(value);
        case 'is_overdue': {
            const rawDate =
                rule.field === 'start_date' || rule.field.startsWith('cf_')
                    ? typeof value === 'string'
                        ? value
                        : null
                    : issue.due_date;
            if (!rawDate) return false;
            const today = resolveTodayIso(todayIso);
            return rawDate.slice(0, 10) < today && issue.status?.category !== 'done';
        }
        case 'eq': {
            if (isEmptyVal(value) && (rule.value === null || rule.value === undefined || rule.value === '')) {
                return true;
            }
            if (isEmptyVal(value) || rule.value === null || rule.value === undefined) return false;
            const pair = toComparablePair(value, rule.value);
            if (!pair) return false;
            if (pair.kind === 'number') return pair.a === pair.b;
            return pair.a.toLowerCase() === pair.b.toLowerCase();
        }
        case 'neq': {
            if (isEmptyVal(value) && (rule.value === null || rule.value === undefined || rule.value === '')) {
                return false;
            }
            if (isEmptyVal(value)) return true;
            if (rule.value === null || rule.value === undefined) return true;
            const pair = toComparablePair(value, rule.value);
            if (!pair) return true;
            if (pair.kind === 'number') return pair.a !== pair.b;
            return pair.a.toLowerCase() !== pair.b.toLowerCase();
        }
        case 'contains': {
            if (isEmptyVal(value) || rule.value === null || rule.value === undefined) return false;
            return String(value).toLowerCase().includes(String(rule.value).toLowerCase());
        }
        case 'gt': {
            const pair = toComparablePair(value, rule.value);
            return pair ? pair.a > pair.b : false;
        }
        case 'gte': {
            const pair = toComparablePair(value, rule.value);
            return pair ? pair.a >= pair.b : false;
        }
        case 'lt': {
            const pair = toComparablePair(value, rule.value);
            return pair ? pair.a < pair.b : false;
        }
        case 'lte': {
            const pair = toComparablePair(value, rule.value);
            return pair ? pair.a <= pair.b : false;
        }
        case 'between': {
            const lower = toComparablePair(value, rule.value);
            const upper = toComparablePair(value, rule.value_to);
            if (!lower || !upper) return false;
            return lower.a >= lower.b && upper.a <= upper.b;
        }
        default:
            return false;
    }
}

export function evaluateConditionalFormatting(
    issue: TableIssueRowDto,
    rules: ConditionalFormattingRule[],
    formulaResults?: Record<string, FormulaEvalResult>,
    rollupValues?: Record<string, FormulaValue>,
    todayIso?: string,
): RowConditionalStyles {
    if (!rules || rules.length === 0) {
        return { rowStyle: null, cellStyles: {} };
    }

    const sorted = [...rules].filter((r) => r.enabled).sort((a, b) => a.priority - b.priority);

    let rowStyle: ConditionalMatchStyle | null = null;
    const cellStyles: Record<string, ConditionalMatchStyle> = {};

    for (const rule of sorted) {
        const val = getRowFieldValue(issue, rule.field, formulaResults, rollupValues);
        if (!evaluateConditionalRule(rule, val, issue, todayIso)) {
            continue;
        }

        const style: ConditionalMatchStyle = {
            tone: rule.tone,
            className: CONDITIONAL_TONE_CLASSES[rule.tone] ?? CONDITIONAL_TONE_CLASSES.neutral,
            bgColor: sanitizeColor(rule.bg_color),
            textColor: sanitizeColor(rule.text_color),
            ruleId: rule.id,
        };

        if (rule.target === 'row') {
            if (!rowStyle) {
                rowStyle = style;
            }
        } else {
            if (!cellStyles[rule.field]) {
                cellStyles[rule.field] = style;
            }
        }
    }

    return { rowStyle, cellStyles };
}
