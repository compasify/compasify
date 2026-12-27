import type { DesignElement, Run } from '@/types/design';

export type RunStyle = Omit<Run, 'text'>;
const STYLE_KEYS = ['font', 'size', 'weight', 'italic', 'underline', 'strike', 'color'] as const;

export function runsOf(element: DesignElement): Run[] {
    return element.runs ?? [{ text: element.text ?? '' }];
}

export function textOf(runs: Run[]): string {
    return runs.map((run) => run.text).join('');
}

function sameStyle(a: Run, b: Run): boolean {
    return STYLE_KEYS.every((key) => a[key] === b[key]);
}

export function tidyRuns(runs: Run[]): Run[] {
    const kept: Run[] = [];
    for (const run of runs) {
        const last = kept.at(-1);
        if (last && (sameStyle(last, run) || run.text === '')) last.text += run.text;
        else if (run.text !== '') kept.push({ ...run });
    }
    return kept.length > 0 ? kept : [{ ...runs[0], text: '' }];
}

function cut(runs: Run[], start: number, end: number): [Run[], Run[], Run[]] {
    const parts: [Run[], Run[], Run[]] = [[], [], []];
    let at = 0;
    for (const run of runs) {
        const [from, to] = [start - at, end - at];
        const pieces = [
            run.text.slice(0, Math.max(0, from)),
            run.text.slice(Math.max(0, from), Math.max(0, to)),
            run.text.slice(Math.max(0, to)),
        ];
        pieces.forEach((text, index) => text && parts[index].push({ ...run, text }));
        at += run.text.length;
    }
    return parts;
}

/** Changes the look of the characters from `start` to `end`. `undefined` goes back to the element's. */
export function styleRange(runs: Run[], start: number, end: number, style: RunStyle): Run[] {
    const [before, inside, after] = cut(runs, start, end);
    const changed = inside.map((run) => {
        const next = { ...run, ...style };
        for (const key of STYLE_KEYS) if (next[key] === undefined) delete next[key];
        return next;
    });
    return tidyRuns([...before, ...changed, ...after]);
}

/** Puts `text` in place of the characters from `start` to `end`, in the look of the text before it. */
export function replaceRange(runs: Run[], start: number, end: number, text: string): Run[] {
    const [before, inside, after] = cut(runs, start, end);
    const look = before.at(-1) ?? inside[0] ?? after[0] ?? runs[0];
    return tidyRuns([...before, { ...look, text }, ...after]);
}

/** The look shared by the characters from `start` to `end`, or of the one before a cursor. */
export function styleAt(element: DesignElement, runs: Run[], start: number, end: number): RunStyle {
    const [before, inside, after] = cut(runs, start, end);
    const found = inside.length > 0 ? inside : [before.at(-1) ?? after[0] ?? runs[0]];
    const style: Record<string, unknown> = {};
    for (const key of STYLE_KEYS) {
        const values = new Set(found.map((run) => run?.[key] ?? element[key]));
        style[key] = values.size === 1 ? [...values][0] : undefined;
    }
    return style;
}

/** The fields that give a whole text one look, also where parts of it had their own. */
export function styleAll(element: DesignElement, style: RunStyle): Partial<DesignElement> {
    const keys = Object.keys(style) as (keyof RunStyle)[];
    const own = element.runs?.some((run) => keys.some((key) => run[key] !== undefined));
    if (!own) return style;
    const cleared = Object.fromEntries(keys.map((key) => [key, undefined])) as RunStyle;
    const runs = runsOf(element);
    return { ...style, runs: styleRange(runs, 0, textOf(runs).length, cleared) };
}
