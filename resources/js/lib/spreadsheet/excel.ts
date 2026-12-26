import type { ICellData, IRange, IStyleData } from '@univerjs/presets';
import type { Cell, CellRichTextValue, CellValue, Workbook as ExcelWorkbook, Worksheet } from 'exceljs';
import { argbOf, hexOf, themeColors } from './colors';
import { fontToEditor, fontToExcel, styleToEditor, styleToExcel } from './styles';
import {
    BOOLEAN,
    type Cells,
    cellsOf,
    NUMBER,
    richTextOf,
    type Sheet,
    STRING,
    textCell,
    type Workbook,
    workbookOf,
} from './workbook';

/** What an Excel file can hold that a spreadsheet page does not keep. */
export type Loss =
    | 'charts'
    | 'pivots'
    | 'macros'
    | 'images'
    | 'comments'
    | 'conditionalFormats'
    | 'validations'
    | 'filters'
    | 'links'
    | 'externalFormulas';

const DAY = 86_400_000;
/** Day zero of Excel, 30 December 1899, counted back from 1970. */
const EPOCH_DAYS = 25_569;
const PIXELS_PER_POINT = 96 / 72;
const CHARACTER = 7;
const PADDING = 5;
/** How Excel writes cells that say nothing about their font. */
const DEFAULT_STYLE: IStyleData = { ff: 'Calibri', fs: 11 };

async function newWorkbook(): Promise<ExcelWorkbook> {
    const library = await import('exceljs');
    // The browser build only has a default export.
    return new (library.Workbook ?? library.default.Workbook)();
}

/** Parts the library drops without a word. The names of all parts stand uncompressed in the file. */
function droppedParts(data: ArrayBuffer): Loss[] {
    const names = new TextDecoder('latin1').decode(data);
    const parts: [Loss, string][] = [
        ['charts', 'xl/charts/chart'],
        ['pivots', 'xl/pivotTables/'],
        ['macros', 'xl/vbaProject.bin'],
        ['comments', 'xl/threadedComments/'],
    ];
    return parts.filter(([, part]) => names.includes(part)).map(([loss]) => loss);
}

function rangeOf(address: string): IRange {
    const [from, to = from] = address.split(':').map((part) => {
        const letters = part.replace(/[^A-Z]/g, '');
        const column = Array.from(letters).reduce((sum, letter) => sum * 26 + letter.charCodeAt(0) - 64, 0);
        return { row: Number(part.replace(/\D/g, '')) - 1, column: column - 1 };
    });
    return { startRow: from.row, startColumn: from.column, endRow: to.row, endColumn: to.column };
}

function richCell({ richText }: CellRichTextValue, theme: string[]): ICellData {
    // The editor ends a paragraph with \r and the whole text with \r\n.
    const pieces = richText.map((run) => ({ text: run.text.replace(/\r\n?|\n/g, '\r'), font: run.font }));
    let at = 0;
    const textRuns = pieces.map((piece) => {
        const st = at;
        at += piece.text.length;
        return { st, ed: at, ts: fontToEditor(piece.font, theme) };
    });
    const dataStream = `${pieces.map((piece) => piece.text).join('')}\r\n`;
    const paragraphs = Array.from(dataStream.matchAll(/\r/g), (mark, index) => ({
        startIndex: mark.index,
        paragraphId: `p${index + 1}`,
    }));
    return { p: { id: 'd', documentStyle: {}, body: { dataStream, textRuns, paragraphs } }, t: STRING };
}

function plainCell(value: CellValue): ICellData {
    if (value === null || value === undefined) return {};
    if (typeof value === 'number') return { v: value, t: NUMBER };
    if (typeof value === 'boolean') return { v: value ? 1 : 0, t: BOOLEAN };
    if (value instanceof Date) return { v: value.getTime() / DAY + EPOCH_DAYS, t: NUMBER };
    if (typeof value === 'object') return 'error' in value ? { v: value.error, t: STRING } : {};
    return textCell(value);
}

function cellToEditor(cell: Cell, theme: string[], lose: (loss: Loss) => void): ICellData {
    const { value } = cell;
    if (value && typeof value === 'object' && !(value instanceof Date)) {
        if ('richText' in value) return richCell(value, theme);
        if ('hyperlink' in value) {
            lose('links');
            const text = value.text as string | CellRichTextValue | undefined;
            return typeof text === 'object' ? richCell(text, theme) : textCell(text ?? value.hyperlink);
        }
        if ('formula' in value || 'sharedFormula' in value) {
            const result = plainCell(value.result as CellValue);
            // Points into another file, which is out of reach here: its last value is all there is.
            if (/\[\d+\]/.test(cell.formula)) {
                lose('externalFormulas');
                return result;
            }
            return { ...result, f: `=${cell.formula}` };
        }
    }
    return plainCell(value);
}

/** Excel shows these two built-in formats in the date order of the reader's computer. */
function withLocalDates(style: IStyleData, shortDate: string): IStyleData {
    const { pattern } = style.n ?? {};
    if (pattern === 'mm-dd-yy') return { ...style, n: { pattern: shortDate } };
    if (pattern === 'm/d/yy "h":mm') return { ...style, n: { pattern: `${shortDate} h:mm` } };
    return style;
}

function readSheet(
    source: Worksheet,
    theme: string[],
    keepStyle: (style: IStyleData) => string | undefined,
    lose: (loss: Loss) => void,
): Sheet {
    const cellData: Cells = {};
    const rowData: NonNullable<Sheet['rowData']> = {};
    source.eachRow({ includeEmpty: true }, (row, number) => {
        if (row.height || row.hidden) {
            rowData[number - 1] = {
                ...(row.height ? { h: Math.round(row.height * PIXELS_PER_POINT), ia: 0 } : {}),
                ...(row.hidden ? { hd: 1 } : {}),
            };
        }
        row.eachCell({ includeEmpty: true }, (cell, column) => {
            if (cell.note) lose('comments');
            const isCovered = cell.isMerged && cell.master !== cell;
            const s = keepStyle(styleToEditor(cell.style, theme));
            const content = isCovered ? {} : cellToEditor(cell, theme, lose);
            if (!s && Object.keys(content).length === 0) return;
            cellData[number - 1] ??= {};
            cellData[number - 1][column - 1] = { ...content, ...(s ? { s } : {}) };
        });
    });

    const columnData: NonNullable<Sheet['columnData']> = {};
    // Missing when the file sets no widths.
    (source.columns ?? []).forEach((column, index) => {
        if (!column.width && !column.hidden) return;
        columnData[index] = {
            ...(column.width ? { w: Math.round(column.width * CHARACTER + PADDING) } : {}),
            ...(column.hidden ? { hd: 1 } : {}),
        };
    });

    // The library reads these but leaves them out of its types.
    const { conditionalFormattings, dataValidations, model } = source as unknown as {
        conditionalFormattings?: unknown[];
        dataValidations?: { model?: object };
        model: { merges?: string[] };
    };
    if (conditionalFormattings?.length) lose('conditionalFormats');
    if (Object.keys(dataValidations?.model ?? {}).length > 0) lose('validations');
    if (source.autoFilter) lose('filters');
    if (source.getImages().length > 0) lose('images');

    // Null when the file does not say how the sheet is shown.
    const view = (source.views as Worksheet['views'] | null)?.[0];
    const [xSplit, ySplit] = view?.state === 'frozen' ? [view.xSplit ?? 0, view.ySplit ?? 0] : [0, 0];
    const tabColor = hexOf(source.properties.tabColor, theme);
    return {
        name: source.name,
        defaultStyle: DEFAULT_STYLE,
        cellData,
        rowData,
        columnData,
        mergeData: (model.merges ?? []).map(rangeOf),
        hidden: source.state === 'visible' ? 0 : 1,
        showGridlines: view?.showGridLines === false ? 0 : 1,
        zoomRatio: (view?.zoomScale || 100) / 100,
        defaultRowHeight: Math.round((source.properties.defaultRowHeight || 15) * PIXELS_PER_POINT),
        defaultColumnWidth: Math.round((source.properties.defaultColWidth || 8.43) * CHARACTER + PADDING),
        ...(tabColor ? { tabColor } : {}),
        ...(xSplit || ySplit ? { freeze: { xSplit, ySplit, startRow: ySplit || -1, startColumn: xSplit || -1 } } : {}),
    };
}

export async function readExcel(
    data: ArrayBuffer,
    shortDate = 'dd/mm/yyyy',
): Promise<{ workbook: Workbook; lost: Loss[] }> {
    const source = await newWorkbook();
    await source.xlsx.load(data);
    if (source.worksheets.length === 0) throw new Error('The file has no sheets.');
    const theme = themeColors((source.model as { themes?: { theme1?: string } }).themes?.theme1);
    const lost = new Set(droppedParts(data));
    const styles: Record<string, IStyleData> = {};
    const known = new Map<string, string>();
    const keepStyle = (source: IStyleData) => {
        const style = withLocalDates(source, shortDate);
        const key = JSON.stringify(style);
        if (key === '{}') return undefined;
        const id = known.get(key) ?? `s${known.size + 1}`;
        known.set(key, id);
        styles[id] = style;
        return id;
    };
    const sheets = source.worksheets.map((sheet) => readSheet(sheet, theme, keepStyle, (loss) => lost.add(loss)));
    return { workbook: { ...workbookOf(sheets, styles), defaultStyle: DEFAULT_STYLE }, lost: [...lost] };
}

function valueToExcel(cell: ICellData, formula: string): CellValue {
    if (formula) {
        const result = cell.t === BOOLEAN ? Boolean(cell.v) : (cell.v ?? undefined);
        return { formula: formula.replace(/^=/, ''), result };
    }
    if (cell.p?.body) {
        const text = richTextOf(cell);
        const richText: CellRichTextValue['richText'] = [];
        let at = 0;
        for (const run of cell.p.body.textRuns ?? []) {
            if (run.st > at) richText.push({ text: text.slice(at, run.st) });
            const piece = text.slice(run.st, run.ed);
            if (piece) richText.push({ text: piece, font: fontToExcel(run.ts ?? {}) });
            at = Math.max(at, run.ed);
        }
        if (at < text.length) richText.push({ text: text.slice(at) });
        return { richText };
    }
    return cell.t === BOOLEAN ? Boolean(cell.v) : (cell.v ?? null);
}

/** Sheet names in Excel are at most 31 characters, without some marks, and differ from each other. */
function sheetName(name: string, taken: Set<string>): string {
    const allowed = name.replace(/[\\/?*:[\]]/g, ' ').replace(/^'+|'+$/g, '');
    const base = allowed.trim() || 'Sheet';
    let next = base.slice(0, 31);
    for (let count = 2; taken.has(next.toLowerCase()); count++) {
        const end = ` (${count})`;
        next = base.slice(0, 31 - end.length) + end;
    }
    taken.add(next.toLowerCase());
    return next;
}

/**
 * Writes the workbook as an .xlsx file. `formulaAt` gives the formula of a cell, as the editor keeps only the first
 * one of a filled-down series.
 */
export async function writeExcel(
    workbook: Workbook,
    formulaAt: (sheetId: string, row: number, column: number) => string,
): Promise<Blob> {
    const target = await newWorkbook();
    const styleOf = (style: ICellData['s']): IStyleData =>
        (typeof style === 'string' ? workbook.styles[style] : style) ?? {};
    const taken = new Set<string>();
    for (const id of workbook.sheetOrder) {
        const source = workbook.sheets[id];
        if (!source) continue;
        const { xSplit = 0, ySplit = 0 } = source.freeze ?? {};
        const tab = argbOf(source.tabColor);
        const view = {
            showGridLines: source.showGridlines !== 0,
            zoomScale: Math.round((source.zoomRatio ?? 1) * 100),
        };
        const sheet = target.addWorksheet(sheetName(source.name ?? '', taken), {
            state: source.hidden ? 'hidden' : 'visible',
            properties: tab ? { tabColor: { argb: tab } } : {},
            views: [xSplit || ySplit ? { ...view, state: 'frozen', xSplit, ySplit } : { ...view, state: 'normal' }],
        });
        for (const [index, column] of Object.entries(source.columnData ?? {})) {
            const written = sheet.getColumn(Number(index) + 1);
            if (column?.s) written.style = styleToExcel(styleOf(column.s));
            if (column?.w) written.width = Math.max(0, (column.w - PADDING) / CHARACTER);
            if (column?.hd) written.hidden = true;
        }
        for (const [index, row] of Object.entries(source.rowData ?? {})) {
            const written = sheet.getRow(Number(index) + 1);
            // Rows that fit their content are left for Excel to size.
            if (row?.h && row.ia === 0) written.height = row.h / PIXELS_PER_POINT;
            if (row?.hd) written.hidden = true;
        }
        for (const { row, column, cell } of cellsOf(source)) {
            const written = sheet.getCell(row + 1, column + 1);
            const formula = cell.f || cell.si ? formulaAt(id, row, column) || cell.f || '' : '';
            written.value = valueToExcel(cell, formula);
            if (cell.s) written.style = styleToExcel({ ...styleOf(workbook.defaultStyle), ...styleOf(cell.s) });
        }
        for (const range of source.mergeData ?? []) {
            // Unlike mergeCells, this keeps the borders of the covered cells.
            sheet.mergeCellsWithoutStyle(
                range.startRow + 1,
                range.startColumn + 1,
                range.endRow + 1,
                range.endColumn + 1,
            );
        }
    }
    return new Blob([await target.xlsx.writeBuffer()], {
        type: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
    });
}
