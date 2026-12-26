import type { ICellData, IWorkbookData, IWorksheetData } from '@univerjs/presets';

/** The workbook as it is saved. */
export type Workbook = Partial<IWorkbookData> & Pick<IWorkbookData, 'sheetOrder' | 'sheets' | 'styles'>;
export type Sheet = Partial<IWorksheetData>;
export type Cells = Record<number, Record<number, ICellData>>;

export const STRING = 1;
export const NUMBER = 2;
export const BOOLEAN = 3;
/** Text that would read as a number, such as a phone number, and must stay text. */
const FORCED_STRING = 4;

const MIN_ROWS = 200;
const MIN_COLUMNS = 26;

export function textCell(text: string): ICellData {
    return { v: text, t: text.trim() !== '' && !Number.isNaN(Number(text)) ? FORCED_STRING : STRING };
}

/** The filled cells of a sheet, top to bottom. */
export function cellsOf(sheet: Sheet): { row: number; column: number; cell: ICellData }[] {
    return Object.entries(sheet.cellData ?? {}).flatMap(([row, columns]) =>
        Object.entries((columns ?? {}) as Record<string, ICellData | null>).flatMap(([column, cell]) =>
            cell ? [{ row: Number(row), column: Number(column), cell }] : [],
        ),
    );
}

export function isEmpty(workbook: Workbook): boolean {
    return Object.values(workbook.sheets).every((sheet) =>
        cellsOf(sheet).every(({ cell }) => !cell.f && !cell.p && (cell.v ?? '') === ''),
    );
}

/** Puts sheets together, with room to go on writing below and beside what they hold. */
export function workbookOf(sheets: Sheet[], styles: IWorkbookData['styles'] = {}): Workbook {
    const placed = sheets.map((sheet, index) => {
        let row = 0;
        let column = 0;
        for (const cell of cellsOf(sheet)) {
            row = Math.max(row, cell.row);
            column = Math.max(column, cell.column);
        }
        return {
            ...sheet,
            id: `sheet-${index + 1}`,
            rowCount: Math.max(MIN_ROWS, row + 51),
            columnCount: Math.max(MIN_COLUMNS, column + 6),
        };
    });
    return {
        styles,
        sheetOrder: placed.map((sheet) => sheet.id),
        sheets: Object.fromEntries(placed.map((sheet) => [sheet.id, sheet])),
    };
}

/** The text of a cell with mixed formatting, which is kept as a small document. */
export const richTextOf = (cell: ICellData): string =>
    (cell.p?.body?.dataStream ?? '').replace(/\r\n$/, '').replace(/\r/g, '\n');
