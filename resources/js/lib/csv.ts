export type CsvCell = string | number | null | undefined;

function escapeCell(value: CsvCell): string {
    if (value === null || value === undefined) return '';
    // Text starting like a formula would run when a spreadsheet opens the file.
    const text = typeof value === 'string' && /^[=+\-@\t\r]/.test(value) ? `'${value}` : String(value);
    return /[",\r\n]/.test(text) ? `"${text.replace(/"/g, '""')}"` : text;
}

export function toCsv(rows: CsvCell[][]): string {
    return `${rows.map((row) => row.map(escapeCell).join(',')).join('\r\n')}\r\n`;
}

export function downloadCsv(filename: string, rows: CsvCell[][]) {
    // The byte order mark makes Excel read Vietnamese text as UTF-8.
    const url = URL.createObjectURL(new Blob([`\uFEFF${toCsv(rows)}`], { type: 'text/csv;charset=utf-8' }));
    const link = document.createElement('a');
    link.href = url;
    link.download = filename;
    link.click();
    URL.revokeObjectURL(url);
}
