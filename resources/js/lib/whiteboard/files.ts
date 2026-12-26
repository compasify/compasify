/** Writes the PDF, Word and ZIP containers that hold an exported board. Pure, so it can be tested alone. */

const encoder = new TextEncoder();

function join(parts: Uint8Array[]): Uint8Array<ArrayBuffer> {
    const all = new Uint8Array(parts.reduce((sum, part) => sum + part.length, 0));
    let at = 0;
    for (const part of parts) {
        all.set(part, at);
        at += part.length;
    }
    return all;
}

export interface PageImage {
    jpeg: Uint8Array;
    /** Size of the picture in pixels. */
    pixels: { width: number; height: number };
    /** Size of the page in points. */
    width: number;
    height: number;
}

/** A PDF with one picture on each page. */
export function pdfOf(pages: PageImage[]): Uint8Array<ArrayBuffer> {
    const parts: Uint8Array[] = [];
    const offsets: number[] = [];
    let length = 0;
    const put = (part: string | Uint8Array) => {
        const bytes = typeof part === 'string' ? encoder.encode(part) : part;
        parts.push(bytes);
        length += bytes.length;
    };
    const object = (body: () => void) => {
        offsets.push(length);
        put(`${offsets.length} 0 obj\n`);
        body();
        put('\nendobj\n');
    };
    const stream = (head: string, data: string | Uint8Array) => {
        put(`<< ${head} /Length ${data.length} >>\nstream\n`);
        put(data);
        put('\nendstream');
    };
    put('%PDF-1.4\n');
    object(() => put('<< /Type /Catalog /Pages 2 0 R >>'));
    object(() =>
        put(`<< /Type /Pages /Count ${pages.length} /Kids [${pages.map((_, i) => `${3 + i * 3} 0 R`).join(' ')}] >>`),
    );
    pages.forEach((page, i) => {
        const [w, h] = [page.width.toFixed(2), page.height.toFixed(2)];
        const first = 3 + i * 3;
        object(() =>
            put(
                `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 ${w} ${h}] /Contents ${first + 1} 0 R /Resources << /XObject << /Board ${first + 2} 0 R >> >> >>`,
            ),
        );
        object(() => stream('', `q ${w} 0 0 ${h} 0 0 cm /Board Do Q`));
        object(() =>
            stream(
                `/Type /XObject /Subtype /Image /Width ${page.pixels.width} /Height ${page.pixels.height} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode`,
                page.jpeg,
            ),
        );
    });
    const table = length;
    put(
        `xref\n0 ${offsets.length + 1}\n0000000000 65535 f \n${offsets.map((at) => `${String(at).padStart(10, '0')} 00000 n \n`).join('')}`,
    );
    put(`trailer\n<< /Size ${offsets.length + 1} /Root 1 0 R >>\nstartxref\n${table}\n%%EOF\n`);
    return join(parts);
}

export function crc32(data: Uint8Array): number {
    let crc = ~0;
    for (const byte of data) {
        crc ^= byte;
        for (let bit = 0; bit < 8; bit++) crc = (crc >>> 1) ^ (crc & 1 ? 0xedb88320 : 0);
    }
    return ~crc >>> 0;
}

/** A ZIP archive that stores its files as they are. */
export function zipOf(files: Record<string, string | Uint8Array>): Uint8Array<ArrayBuffer> {
    const parts: Uint8Array[] = [];
    const directory: Uint8Array[] = [];
    let offset = 0;
    const header = (signature: number, fields: [size: 2 | 4, value: number][]) => {
        const bytes = new Uint8Array(4 + fields.reduce((sum, [size]) => sum + size, 0));
        const view = new DataView(bytes.buffer);
        view.setUint32(0, signature, true);
        let at = 4;
        for (const [size, value] of fields) {
            if (size === 2) view.setUint16(at, value, true);
            else view.setUint32(at, value, true);
            at += size;
        }
        return bytes;
    };
    for (const [path, content] of Object.entries(files)) {
        const name = encoder.encode(path);
        const data = typeof content === 'string' ? encoder.encode(content) : content;
        // Version, UTF-8 names, stored, 1 January 1980, checksum, both sizes, length of the name, no extras.
        const common: [2 | 4, number][] = [
            [2, 20],
            [2, 0x0800],
            [2, 0],
            [2, 0],
            [2, 0x21],
            [4, crc32(data)],
            [4, data.length],
            [4, data.length],
            [2, name.length],
            [2, 0],
        ];
        const local = join([header(0x04034b50, common), name, data]);
        directory.push(header(0x02014b50, [[2, 20], ...common, [2, 0], [2, 0], [2, 0], [4, 0], [4, offset]]), name);
        parts.push(local);
        offset += local.length;
    }
    const central = join(directory);
    const count = Object.keys(files).length;
    const end = header(0x06054b50, [
        [2, 0],
        [2, 0],
        [2, count],
        [2, count],
        [4, central.length],
        [4, offset],
        [2, 0],
    ]);
    return join([...parts, central, end]);
}
