import type { Box, WhiteboardElement } from './elements';

export const MAX_ROWS = 60;
export const MAX_COLUMNS = 20;
const COLUMN_WIDTH = 150;
const ROW_HEIGHT = 40;
export const MIN_COLUMN = 48;

export interface Cell {
    row: number;
    column: number;
}

/** The fields of a table in the form everything else relies on: as many sizes as there are cells. */
export function tableOf(el: WhiteboardElement) {
    const cells = el.cells?.length ? el.cells : [['']];
    const columns = Math.max(1, ...cells.map((row) => row.length));
    return {
        cells: cells.map((row) => Array.from({ length: columns }, (_, i) => row[i] ?? '')),
        columns: Array.from({ length: columns }, (_, i) => el.columns?.[i] ?? COLUMN_WIDTH),
        rows: cells.map((_, i) => el.rows?.[i] ?? ROW_HEIGHT),
    };
}

const sum = (values: number[]) => values.reduce((all, value) => all + value, 0);

function sized(el: WhiteboardElement, table: ReturnType<typeof tableOf>): WhiteboardElement {
    return { ...el, ...table, w: sum(table.columns), h: sum(table.rows) };
}

export function tableFields(cells: string[][], width = COLUMN_WIDTH, height = ROW_HEIGHT) {
    const columns = Math.max(1, ...cells.map((row) => row.length));
    return {
        cells,
        columns: Array.from({ length: columns }, () => width),
        rows: cells.map(() => height),
        w: columns * width,
        h: cells.length * height,
    };
}

export const emptyCells = (rows: number, columns: number) =>
    Array.from({ length: rows }, () => Array.from({ length: columns }, () => ''));

/** Writes a cell; its row grows when the text needs more room. */
export function withCell(el: WhiteboardElement, cell: Cell, text: string, height: number): WhiteboardElement {
    const table = tableOf(el);
    table.cells[cell.row][cell.column] = text;
    table.rows[cell.row] = Math.max(table.rows[cell.row], height);
    return sized(el, table);
}

export function withRow(el: WhiteboardElement, at: number): WhiteboardElement {
    const table = tableOf(el);
    if (table.rows.length >= MAX_ROWS) return el;
    table.cells.splice(
        at,
        0,
        table.columns.map(() => ''),
    );
    table.rows.splice(at, 0, ROW_HEIGHT);
    return sized(el, table);
}

export function withColumn(el: WhiteboardElement, at: number): WhiteboardElement {
    const table = tableOf(el);
    if (table.columns.length >= MAX_COLUMNS) return el;
    for (const row of table.cells) row.splice(at, 0, '');
    table.columns.splice(at, 0, table.columns[Math.max(0, at - 1)]);
    return sized(el, table);
}

export function withoutRow(el: WhiteboardElement, at: number): WhiteboardElement {
    const table = tableOf(el);
    if (table.rows.length < 2) return el;
    table.cells.splice(at, 1);
    table.rows.splice(at, 1);
    return sized(el, table);
}

export function withoutColumn(el: WhiteboardElement, at: number): WhiteboardElement {
    const table = tableOf(el);
    if (table.columns.length < 2) return el;
    for (const row of table.cells) row.splice(at, 1);
    table.columns.splice(at, 1);
    return sized(el, table);
}

export function withColumnWidth(el: WhiteboardElement, column: number, width: number): WhiteboardElement {
    const table = tableOf(el);
    table.columns[column] = Math.max(MIN_COLUMN, Math.round(width));
    return sized(el, table);
}

/** Spreads a new size over the rows and columns. */
export function resizedTable(el: WhiteboardElement, box: Box): WhiteboardElement {
    const table = tableOf(el);
    const spread = (sizes: number[], total: number, least: number) => {
        const factor = total / Math.max(1, sum(sizes));
        return sizes.map((size) => Math.max(least, Math.round(size * factor)));
    };
    return sized(
        { ...el, x: box.x, y: box.y },
        {
            cells: table.cells,
            columns: spread(table.columns, box.w, MIN_COLUMN),
            rows: spread(table.rows, box.h, 28),
        },
    );
}

/** Everything an element says, for finding, copying and exporting it. */
export const textOf = (el: WhiteboardElement): string =>
    el.type === 'table'
        ? tableOf(el)
              .cells.map((row) => row.join('\t'))
              .join('\n')
              .trim()
        : el.type === 'stamp'
          ? ''
          : (el.text ?? '');
