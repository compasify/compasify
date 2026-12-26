import { parseTable } from '@/lib/whiteboard/import';
import {
    BOOLEAN,
    type Cells,
    cellsOf,
    NUMBER,
    richTextOf,
    type Sheet,
    textCell,
    type Workbook,
    workbookOf,
} from './workbook';

/** Numbers as people type them. Codes such as 007 stay text, so their zeros survive. */
const PLAIN_NUMBER = /^-?(?:0|[1-9]\d{0,14})(?:\.\d+)?$/;

export function readCsv(text: string, name: string): Workbook {
    const cellData: Cells = {};
    parseTable(text, true).forEach((row, index) => {
        row.forEach((value, column) => {
            if (value === '') return;
            cellData[index] ??= {};
            cellData[index][column] = PLAIN_NUMBER.test(value) ? { v: Number(value), t: NUMBER } : textCell(value);
        });
    });
    return workbookOf([{ name, cellData }]);
}

/** Whether a number format writes a date or a time, looking past its quoted text and its color or locale parts. */
const isDateFormat = (pattern: string) => /[dmyhs]/i.test(pattern.replace(/"[^"]*"|\[[^\]]*\]|\\./g, ''));

/**
 * The values of one sheet, without formulas and formatting. Dates are kept as day counts, so they are written the way
 * `displayAt` shows them.
 */
export function csvRowsOf(
    sheet: Sheet,
    styles: Workbook['styles'],
    displayAt: (row: number, column: number) => string,
): string[][] {
    const rows: string[][] = [];
    let width = 0;
    for (const { row, column, cell } of cellsOf(sheet)) {
        const pattern = (typeof cell.s === 'string' ? styles[cell.s] : cell.s)?.n?.pattern;
        const isDate = typeof cell.v === 'number' && cell.t !== BOOLEAN && pattern && isDateFormat(pattern);
        const plain = cell.t === BOOLEAN ? (cell.v ? 'TRUE' : 'FALSE') : String(cell.v ?? '');
        const value = isDate ? displayAt(row, column) : plain;
        const text = cell.p ? richTextOf(cell) : value;
        if (text === '') continue;
        while (rows.length <= row) rows.push([]);
        rows[row][column] = text;
        width = Math.max(width, column + 1);
    }
    return rows.map((row) => Array.from({ length: width }, (_, column) => row[column] ?? ''));
}
