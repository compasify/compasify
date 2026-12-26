import type { DatabaseColumnType } from '@/components/docs/InlineDatabaseView';

export type DatabaseCalculation =
    | 'entries'
    | 'filled'
    | 'empty'
    | 'unique'
    | 'percent_empty'
    | 'percent_filled'
    | 'sum'
    | 'average'
    | 'median'
    | 'min'
    | 'max'
    | 'earliest'
    | 'latest'
    | 'checked'
    | 'unchecked'
    | 'percent_checked';

const COUNTS: DatabaseCalculation[] = ['entries', 'filled', 'unique', 'empty', 'percent_empty', 'percent_filled'];

/** The calculations that make sense for a kind of column, the most useful first. */
export function calculationsFor(type: DatabaseColumnType): DatabaseCalculation[] {
    if (type === 'checkbox') return ['checked', 'unchecked', 'percent_checked', 'entries'];
    if (type === 'date') return ['earliest', 'latest', ...COUNTS];
    if (type === 'number' || type === 'rollup' || type === 'formula')
        return ['sum', 'average', 'median', 'min', 'max', ...COUNTS];
    return COUNTS;
}

const isEmpty = (value: unknown) =>
    value === null || value === undefined || value === '' || (Array.isArray(value) && value.length === 0);

/** A cell as a number; formulas can also give text, which is left out. */
function toNumber(value: unknown): number | null {
    if (isEmpty(value) || typeof value === 'boolean' || Array.isArray(value)) return null;
    const n = Number(value);
    return Number.isFinite(n) ? n : null;
}

/** The figure for one column, formatted for reading, or null when there is nothing to work it out from. */
export function calculate(kind: DatabaseCalculation, values: unknown[], locale: string): string | null {
    const number = (n: number) => n.toLocaleString(locale, { maximumFractionDigits: 2 });
    const percent = (part: number) =>
        values.length === 0
            ? null
            : (part / values.length).toLocaleString(locale, { style: 'percent', maximumFractionDigits: 1 });
    const filled = values.filter((value) => !isEmpty(value));
    const checked = values.filter((value) => value === true).length;

    switch (kind) {
        case 'entries':
            return number(values.length);
        case 'filled':
            return number(filled.length);
        case 'empty':
            return number(values.length - filled.length);
        case 'unique':
            return number(new Set(filled.map((value) => JSON.stringify(value))).size);
        case 'percent_empty':
            return percent(values.length - filled.length);
        case 'percent_filled':
            return percent(filled.length);
        case 'checked':
            return number(checked);
        case 'unchecked':
            return number(values.length - checked);
        case 'percent_checked':
            return percent(checked);
        case 'earliest':
        case 'latest': {
            // Dates are stored as YYYY-MM-DD, so they sort as text.
            const dates = filled.map(String).sort();
            const day = kind === 'earliest' ? dates[0] : dates[dates.length - 1];
            if (!day) return null;
            const date = new Date(`${day.slice(0, 10)}T00:00:00Z`);
            return Number.isNaN(date.getTime()) ? day : date.toLocaleDateString(locale, { timeZone: 'UTC' });
        }
    }

    const numbers = values
        .map(toNumber)
        .filter((n) => n !== null)
        .sort((a, b) => a - b);
    if (numbers.length === 0) return null;
    const sum = numbers.reduce((total, n) => total + n, 0);
    const middle = Math.floor(numbers.length / 2);
    switch (kind) {
        case 'sum':
            return number(sum);
        case 'average':
            return number(sum / numbers.length);
        case 'median':
            return number(numbers.length % 2 ? numbers[middle] : (numbers[middle - 1] + numbers[middle]) / 2);
        case 'min':
            return number(numbers[0]);
        case 'max':
            return number(numbers[numbers.length - 1]);
    }
}
