import { Workbook as ExcelWorkbook } from 'exceljs';
import { describe, expect, it } from 'vite-plus/test';
import { argbOf, hexOf, themeColors } from '../colors';
import { csvRowsOf, readCsv } from '../csv';
import { readExcel, writeExcel } from '../excel';
import { isEmpty, type Workbook, workbookOf } from '../workbook';

async function fileOf(fill: (book: ExcelWorkbook) => void): Promise<ArrayBuffer> {
    const book = new ExcelWorkbook();
    fill(book);
    return (await book.xlsx.writeBuffer()) as ArrayBuffer;
}

const formulaIn = (workbook: Workbook) => (sheetId: string, row: number, column: number) =>
    workbook.sheets[sheetId]?.cellData?.[row]?.[column]?.f ?? '';

describe('Excel files', () => {
    it('keeps values, formulas, formatting and layout both ways', async () => {
        const data = await fileOf((book) => {
            const sheet = book.addWorksheet('Ngân sách', { views: [{ state: 'frozen', xSplit: 0, ySplit: 1 }] });
            sheet.getCell('A1').value = 'Hạng mục';
            sheet.getCell('A1').style = {
                font: { name: 'Arial', size: 14, bold: true, color: { argb: 'FFFF0000' } },
                fill: { type: 'pattern', pattern: 'solid', fgColor: { argb: 'FF00FF00' } },
                border: { bottom: { style: 'thick', color: { argb: 'FF0000FF' } } },
                alignment: { horizontal: 'center', wrapText: true },
            };
            sheet.getCell('A2').value = '0912345678';
            sheet.getCell('B2').value = 1500;
            sheet.getCell('B2').numFmt = '#,##0';
            sheet.getCell('B3').value = { formula: 'B2*2', result: 3000 };
            sheet.getCell('C2').value = new Date(Date.UTC(2026, 11, 27));
            sheet.getCell('C2').numFmt = 'mm-dd-yy';
            sheet.getCell('D2').value = true;
            sheet.getCell('E2').value = { richText: [{ text: 'thường ' }, { text: 'đậm', font: { bold: true } }] };
            sheet.mergeCells('A5:C6');
            sheet.getColumn(1).width = 30;
            sheet.getRow(1).height = 36;
            book.addWorksheet('Ẩn', { state: 'hidden' });
        });

        const { workbook, lost } = await readExcel(data);
        expect(lost).toEqual([]);
        const sheet = workbook.sheets['sheet-1'];
        const cells = sheet?.cellData ?? {};
        expect(cells[1][0]).toMatchObject({ v: '0912345678', t: 4 });
        expect(cells[2][1]).toMatchObject({ v: 3000, f: '=B2*2' });
        // 27 December 2026, counted in days as Excel does.
        expect(cells[1][2]?.v).toBe(46383);
        expect(workbook.styles[cells[1][2]?.s as string]).toMatchObject({ n: { pattern: 'dd/mm/yyyy' } });
        expect(cells[1][3]).toMatchObject({ v: 1, t: 3 });
        expect(sheet?.mergeData).toEqual([{ startRow: 4, startColumn: 0, endRow: 5, endColumn: 2 }]);
        expect(sheet?.freeze).toMatchObject({ ySplit: 1, startRow: 1 });
        expect(workbook.sheets['sheet-2']?.hidden).toBe(1);

        const back = new ExcelWorkbook();
        const file = await writeExcel(workbook, formulaIn(workbook));
        await back.xlsx.load(await file.arrayBuffer());
        const again = back.getWorksheet('Ngân sách');
        expect(again?.getCell('A1').value).toBe('Hạng mục');
        expect(again?.getCell('A1').font).toMatchObject({ name: 'Arial', size: 14, bold: true });
        expect(again?.getCell('A1').font.color?.argb).toBe('FFFF0000');
        expect(again?.getCell('A1').fill).toMatchObject({ pattern: 'solid', fgColor: { argb: 'FF00FF00' } });
        expect(again?.getCell('A1').border.bottom).toMatchObject({ style: 'thick', color: { argb: 'FF0000FF' } });
        expect(again?.getCell('A1').alignment).toMatchObject({ horizontal: 'center', wrapText: true });
        expect(again?.getCell('A2').value).toBe('0912345678');
        expect(again?.getCell('B2').numFmt).toBe('#,##0');
        expect(again?.getCell('B3').value).toMatchObject({ formula: 'B2*2', result: 3000 });
        expect(again?.getCell('C2').value).toEqual(new Date(Date.UTC(2026, 11, 27)));
        expect(again?.getCell('D2').value).toBe(true);
        expect(again?.getCell('E2').text).toBe('thường đậm');
        expect(again?.getCell('C6').master.address).toBe('A5');
        expect(again?.getColumn(1).width).toBeCloseTo(30, 0);
        expect(again?.getRow(1).height).toBe(36);
        expect(back.getWorksheet('Ẩn')?.state).toBe('hidden');
    });

    it('names what it leaves out and keeps the last value of a formula into another file', async () => {
        const data = await fileOf((book) => {
            const sheet = book.addWorksheet('A');
            sheet.getCell('A1').value = { text: 'Trang chủ', hyperlink: 'https://example.com' };
            sheet.getCell('A2').value = { formula: '[1]Sheet1!A1', result: 7 };
            sheet.getCell('A3').value = 1;
            sheet.getCell('A3').note = 'ghi chú';
            sheet.getCell('A4').dataValidation = { type: 'list', formulae: ['"a,b"'] };
            sheet.autoFilter = 'A1:A3';
        });
        const { workbook, lost } = await readExcel(data);
        expect([...lost].sort()).toEqual(['comments', 'externalFormulas', 'filters', 'links', 'validations']);
        const cells = workbook.sheets['sheet-1']?.cellData ?? {};
        expect(cells[0][0]?.v).toBe('Trang chủ');
        expect(cells[1][0]).toMatchObject({ v: 7 });
        expect(cells[1][0]?.f).toBeUndefined();
    });

    it('gives sheets names that Excel accepts', async () => {
        const long = 'Kế hoạch chi tiết quý 4 năm 2026 và quý 1';
        const workbook = workbookOf([{ name: 'a/b' }, { name: long }, { name: long }, { name: '' }]);
        const back = new ExcelWorkbook();
        await back.xlsx.load(await (await writeExcel(workbook, () => '')).arrayBuffer());
        const names = back.worksheets.map((sheet) => sheet.name);
        expect(names[0]).toBe('a b');
        expect(new Set(names).size).toBe(4);
        expect(names.every((name) => name.length > 0 && name.length <= 31)).toBe(true);
    });
});

describe('CSV files', () => {
    it('reads numbers as numbers, keeps codes as text and blank rows in place', () => {
        const workbook = readCsv('Mã;Giá\n007;12.5\n\n"a;b";-3\n', 'gia');
        const sheet = workbook.sheets['sheet-1'] ?? {};
        expect(sheet.cellData?.[1]?.[0]).toMatchObject({ v: '007', t: 4 });
        expect(sheet.cellData?.[1]?.[1]).toMatchObject({ v: 12.5, t: 2 });
        expect(csvRowsOf(sheet, {}, () => 'shown')).toEqual([
            ['Mã', 'Giá'],
            ['007', '12.5'],
            ['', ''],
            ['a;b', '-3'],
        ]);
    });

    it('writes dates as shown and other numbers as they are', () => {
        const sheet = {
            cellData: { 0: { 0: { v: 46383, s: 'date' }, 1: { v: 1500, s: 'money' }, 2: { v: 1, t: 3, s: 'date' } } },
        };
        const styles = { date: { n: { pattern: 'dd/mm/yyyy' } }, money: { n: { pattern: '[Red]#,##0 "đồng/m"' } } };
        expect(csvRowsOf(sheet, styles, () => '27/12/2026')).toEqual([['27/12/2026', '1500', 'TRUE']]);
    });

    it('tells an empty workbook from a filled one', () => {
        expect(isEmpty(readCsv('', 'a'))).toBe(true);
        expect(isEmpty(readCsv('0', 'a'))).toBe(false);
    });
});

describe('colors', () => {
    it('resolves theme colors with their tint', () => {
        const theme = themeColors('<a:accent1><a:srgbClr val="4472c4"/></a:accent1>');
        expect(hexOf({ theme: 4 }, theme)).toBe('#4472C4');
        expect(hexOf({ theme: 0, tint: -0.5 } as never, theme)).toBe('#808080');
        expect(hexOf(undefined, theme)).toBeNull();
    });

    it('reads the ways a color is written on a page', () => {
        expect(argbOf('#fa0')).toBe('FFFFAA00');
        expect(argbOf('rgb(1, 2, 3)')).toBe('FF010203');
        expect(argbOf(null)).toBeNull();
    });
});
