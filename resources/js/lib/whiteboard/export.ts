import type { WhiteboardIssue } from '@/types/whiteboard';
import { inReadingOrder } from './arrange';
import { type Box, contains, extentOf, type WhiteboardElement } from './elements';
import { pdfOf, zipOf } from './files';
import { isBoardImage } from './images';
import { webAddress } from './links';
import { boardPicture, canvasMeasure, escapeXml, type Picture } from './render';
import { tableOf, textOf } from './table';

export const EXPORT_FORMATS = ['png', 'svg', 'pdf', 'docx', 'csv', 'json'] as const;
export type ExportFormat = (typeof EXPORT_FORMATS)[number];

export interface ExportSource {
    title: string;
    elements: WhiteboardElement[];
    issues: Map<number, WhiteboardIssue>;
}

/** Browsers refuse to draw pictures much larger than this. */
const MAX_SIDE = 12_000;
const MAX_PIXELS = 80_000_000;

const asDataUrl = (blob: Blob): Promise<string> =>
    new Promise((resolve, reject) => {
        const reader = new FileReader();
        reader.onload = () => resolve(reader.result as string);
        reader.onerror = () => reject(reader.error);
        reader.readAsDataURL(blob);
    });

/** The pictures on the board by their address, ready to be put into a file. */
export async function loadImages(elements: WhiteboardElement[]): Promise<Map<string, string>> {
    const addresses = [...new Set(elements.map((el) => el.src).filter((src): src is string => isBoardImage(src)))];
    const loaded = await Promise.all(
        addresses.map(async (src): Promise<[string, string] | null> => {
            const res = await fetch(src, { credentials: 'same-origin' }).catch(() => null);
            return res?.ok ? [src, await asDataUrl(await res.blob())] : null;
        }),
    );
    return new Map(loaded.filter((item) => item !== null));
}

export async function pictureOf(
    source: ExportSource,
    options: { background?: boolean; area?: Box; padding?: number } = {},
): Promise<Picture> {
    return boardPicture(source.elements, {
        issues: source.issues,
        images: await loadImages(source.elements),
        measure: canvasMeasure(),
        ...options,
    });
}

async function paint(picture: Picture, scale: number): Promise<HTMLCanvasElement> {
    const url = URL.createObjectURL(new Blob([picture.svg], { type: 'image/svg+xml' }));
    try {
        const image = new Image();
        image.src = url;
        await image.decode();
        const { width, height } = picture;
        const factor = Math.min(scale, MAX_SIDE / width, MAX_SIDE / height, Math.sqrt(MAX_PIXELS / (width * height)));
        const canvas = document.createElement('canvas');
        canvas.width = Math.max(1, Math.round(width * factor));
        canvas.height = Math.max(1, Math.round(height * factor));
        canvas.getContext('2d')?.drawImage(image, 0, 0, canvas.width, canvas.height);
        return canvas;
    } finally {
        URL.revokeObjectURL(url);
    }
}

async function bytesOf(canvas: HTMLCanvasElement, type: string): Promise<Blob> {
    const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, type, 0.92));
    if (!blob) throw new Error('The browser could not draw the picture.');
    return blob;
}

export async function pngOf(source: ExportSource, scale: number, background: boolean): Promise<Blob> {
    return bytesOf(await paint(await pictureOf(source, { background }), scale), 'image/png');
}

async function pdfFile(source: ExportSource, bySection: boolean): Promise<Blob> {
    const sections = bySection ? sectionsOf(source.elements) : [];
    const areas: (Box | undefined)[] = sections.length > 0 ? sections : [undefined];
    const pages = [];
    for (const area of areas) {
        const picture = await pictureOf(source, { area, padding: area ? 16 : 32 });
        const canvas = await paint(picture, 2);
        const jpeg = await bytesOf(canvas, 'image/jpeg');
        // A PDF page is at most 14,400 points long.
        const points = Math.min(0.75, 14_400 / Math.max(picture.width, picture.height));
        pages.push({
            jpeg: new Uint8Array(await jpeg.arrayBuffer()),
            pixels: { width: canvas.width, height: canvas.height },
            width: picture.width * points,
            height: picture.height * points,
        });
    }
    return new Blob([pdfOf(pages)], { type: 'application/pdf' });
}

export function sectionsOf(elements: WhiteboardElement[]): WhiteboardElement[] {
    return inReadingOrder(elements.filter((el) => el.type === 'section'));
}

/** What the board says, section by section; the last part holds what lies outside every section. */
export function outlineOf(
    elements: WhiteboardElement[],
): { section: WhiteboardElement | null; items: WhiteboardElement[] }[] {
    const sections = sectionsOf(elements);
    const parts = [...sections, null].map((section) => ({ section, items: [] as WhiteboardElement[] }));
    const said = elements.filter(
        (el) => el.type !== 'section' && el.type !== 'connector' && (textOf(el).trim() || el.issue_key),
    );
    for (const el of inReadingOrder(said)) {
        const box = extentOf(el);
        // The smallest section around it, as sections can lie inside each other.
        const home = sections
            .filter((section) => box && contains(section, box))
            .sort((a, b) => a.w * a.h - b.w * b.h)[0];
        parts.find((part) => part.section === (home ?? null))?.items.push(el);
    }
    return parts.filter((part) => part.section || part.items.length > 0);
}

export function csvRows(source: ExportSource): string[][] {
    return [
        ['section', 'type', 'text', 'issue', 'status', 'color'],
        ...outlineOf(source.elements).flatMap(({ section, items }) =>
            items.map((el) => {
                const issue = source.issues.get(el.linked_issue_id ?? 0);
                return [
                    section?.text ?? '',
                    el.type,
                    textOf(el) || issue?.summary || el.href || '',
                    el.issue_key ?? '',
                    issue?.status.name ?? '',
                    el.color ?? '',
                ];
            }),
        ),
    ];
}

const PIXEL = 9525;
const RELATIONS = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships';

/** The picture of the board, then everything written on it as text that can be edited. */
export function wordFiles(
    source: ExportSource,
    picture: { png: Uint8Array; width: number; height: number },
    otherItems: string,
    origin: string,
): Record<string, string | Uint8Array> {
    const run = (text: string, style = '') =>
        `<w:r>${style ? `<w:rPr>${style}</w:rPr>` : ''}${text
            .split('\n')
            .map((line, i) => `${i > 0 ? '<w:br/>' : ''}<w:t xml:space="preserve">${escapeXml(line)}</w:t>`)
            .join('')}</w:r>`;
    const paragraph = (content: string, style?: string) =>
        `<w:p>${style ? `<w:pPr><w:pStyle w:val="${style}"/></w:pPr>` : ''}${content}</w:p>`;

    const wordTable = (el: WhiteboardElement) => {
        const { cells, columns } = tableOf(el);
        const width = columns.reduce((all, column) => all + column, 0);
        // The page leaves 14,570 twentieths of a point.
        const fit = Math.min(15, 14_570 / width);
        const line = (side: string) => `<w:${side} w:val="single" w:sz="4" w:color="B7B9BE"/>`;
        const borders = ['top', 'left', 'bottom', 'right', 'insideH', 'insideV'].map(line).join('');
        const rows = cells.map(
            (row, r) =>
                `<w:tr>${row
                    .map(
                        (cell, c) =>
                            `<w:tc><w:tcPr><w:tcW w:w="${Math.round(columns[c] * fit)}" w:type="dxa"/></w:tcPr>${paragraph(run(cell, el.head && r === 0 ? '<w:b/>' : ''))}</w:tc>`,
                    )
                    .join('')}</w:tr>`,
        );
        const grid = columns.map((column) => `<w:gridCol w:w="${Math.round(column * fit)}"/>`).join('');
        // Word joins two tables that have no paragraph between them.
        return `<w:tbl><w:tblPr><w:tblW w:w="${Math.round(width * fit)}" w:type="dxa"/><w:tblBorders>${borders}</w:tblBorders></w:tblPr><w:tblGrid>${grid}</w:tblGrid>${rows.join('')}</w:tbl>${paragraph('')}`;
    };

    const links: string[] = [];
    const body = outlineOf(source.elements).flatMap(({ section, items }, i, all) => {
        const heading = section?.text?.trim() || (section ? '…' : all.length > 1 ? otherItems : '');
        return [
            ...(heading ? [paragraph(run(heading), 'Heading2')] : []),
            ...items.map((el) => {
                const issue = source.issues.get(el.linked_issue_id ?? 0);
                const text = el.text?.trim() || issue?.summary || '';
                const linked = (href: string, label: string) => {
                    links.push(href);
                    return `<w:hyperlink r:id="link${links.length}">${run(label, '<w:color w:val="1558BC"/><w:u w:val="single"/>')}</w:hyperlink>`;
                };
                if (el.type === 'table') return wordTable(el);
                const address = el.type === 'link' && webAddress(el.href);
                if (address) return paragraph(linked(address, text || address), 'ListItem');
                if (!el.issue_key) return paragraph(run(text), el.type === 'note' ? undefined : 'ListItem');
                const link = linked(`${origin}/browse/${encodeURIComponent(el.issue_key)}`, el.issue_key);
                return paragraph(`${link}${run(` ${text}${issue ? ` (${issue.status.name})` : ''}`)}`, 'ListItem');
            }),
        ];
    });
    // A4 on its side with 2 cm margins leaves 971 by 640 pixels, less the title.
    const fit = Math.min(971 / picture.width, 570 / picture.height, 1);
    const size = `cx="${Math.round(picture.width * fit * PIXEL)}" cy="${Math.round(picture.height * fit * PIXEL)}"`;
    const drawing = `<w:r><w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent ${size}/><wp:docPr id="1" name="${escapeXml(source.title)}"/><a:graphic xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:nvPicPr><pic:cNvPr id="1" name="board.png"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="board"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext ${size}/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>`;
    const xml = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n';
    const word = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"';
    const heading = (id: string, name: string, points: number) =>
        `<w:style w:type="paragraph" w:styleId="${id}"><w:name w:val="${name}"/><w:basedOn w:val="Normal"/><w:pPr><w:keepNext/><w:spacing w:before="200" w:after="80"/></w:pPr><w:rPr><w:b/><w:sz w:val="${points * 2}"/></w:rPr></w:style>`;
    return {
        '[Content_Types].xml': `${xml}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/><Override PartName="/word/numbering.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml"/></Types>`,
        '_rels/.rels': `${xml}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="document" Type="${RELATIONS}/officeDocument" Target="word/document.xml"/></Relationships>`,
        'word/_rels/document.xml.rels': `${xml}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="styles" Type="${RELATIONS}/styles" Target="styles.xml"/><Relationship Id="numbering" Type="${RELATIONS}/numbering" Target="numbering.xml"/><Relationship Id="board" Type="${RELATIONS}/image" Target="media/board.png"/>${links
            .map(
                (href, i) =>
                    `<Relationship Id="link${i + 1}" Type="${RELATIONS}/hyperlink" Target="${escapeXml(href)}" TargetMode="External"/>`,
            )
            .join('')}</Relationships>`,
        'word/styles.xml': `${xml}<w:styles ${word}><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:cs="Calibri"/><w:sz w:val="22"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="80"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>${heading('Heading1', 'heading 1', 18)}${heading('Heading2', 'heading 2', 14)}<w:style w:type="paragraph" w:styleId="ListItem"><w:name w:val="List Bullet"/><w:basedOn w:val="Normal"/><w:pPr><w:numPr><w:numId w:val="1"/></w:numPr></w:pPr></w:style></w:styles>`,
        'word/numbering.xml': `${xml}<w:numbering ${word}><w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="•"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="360" w:hanging="260"/></w:pPr></w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>`,
        'word/document.xml': `${xml}<w:document ${word} xmlns:r="${RELATIONS}" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"><w:body>${paragraph(run(source.title), 'Heading1')}${paragraph(drawing)}${body.join('')}<w:sectPr><w:pgSz w:w="16838" w:h="11906" w:orient="landscape"/><w:pgMar w:top="1134" w:right="1134" w:bottom="1134" w:left="1134" w:header="567" w:footer="567" w:gutter="0"/></w:sectPr></w:body></w:document>`,
        'word/media/board.png': picture.png,
    };
}

export const BOARD_FILE = 'compasify-whiteboard';

export async function exportBoard(
    format: ExportFormat,
    source: ExportSource,
    options: { scale: number; background: boolean; bySection: boolean; otherItems: string },
): Promise<Blob> {
    if (format === 'png') return pngOf(source, options.scale, options.background);
    if (format === 'svg') {
        const { svg } = await pictureOf(source, { background: options.background });
        return new Blob([svg], { type: 'image/svg+xml' });
    }
    if (format === 'pdf') return pdfFile(source, options.bySection);
    if (format === 'docx') {
        const picture = await pictureOf(source);
        const png = await bytesOf(await paint(picture, 2), 'image/png');
        const files = wordFiles(
            source,
            { ...picture, png: new Uint8Array(await png.arrayBuffer()) },
            options.otherItems,
            window.location.origin,
        );
        return new Blob([zipOf(files)], {
            type: 'application/vnd.openxmlformats-officedocument.wordprocessingml.document',
        });
    }
    if (format === 'csv') throw new Error('CSV is written by downloadCsv.');
    const file = {
        type: BOARD_FILE,
        version: 1,
        origin: window.location.origin,
        title: source.title,
        elements: source.elements,
        files: Object.fromEntries(await loadImages(source.elements)),
    };
    return new Blob([JSON.stringify(file)], { type: 'application/json' });
}

export function download(blob: Blob, filename: string) {
    const url = URL.createObjectURL(blob);
    const link = document.createElement('a');
    link.href = url;
    link.download = filename;
    link.click();
    window.setTimeout(() => URL.revokeObjectURL(url), 10_000);
}

export const fileName = (title: string, extension: string) =>
    `${
        title
            .replace(/[\\/:*?"<>|\p{Cc}]+/gu, ' ')
            .trim()
            .slice(0, 100) || 'whiteboard'
    }.${extension}`;
