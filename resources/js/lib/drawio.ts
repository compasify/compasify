/** Same limits as `compasify_richtext::drawio`. */
export const DRAWIO_MAX_XML_BYTES = 400 * 1024;
const MAX_TITLE_CHARS = 160;
const FILE_SUFFIX = /\.(?:drawio|dio)(?:\.svg)?$|\.drawio\.xml$/i;

export const DRAWIO_ACCEPT = '.drawio,.dio,.svg,.xml';

export type DrawioReadError = 'none' | 'tooLarge';
export type DrawioReadResult = { xml: string } | { error: DrawioReadError };

export function isDrawioFilename(name: string): boolean {
    return FILE_SUFFIX.test(name.trim());
}

export function cleanDrawioTitle(raw: unknown): string {
    if (typeof raw !== 'string') return '';
    // "-->" would end the Markdown comment that carries the title.
    return Array.from(raw.replaceAll('-->', '').trim()).slice(0, MAX_TITLE_CHARS).join('').trimEnd();
}

export function drawioTitleFromFilename(name: string): string {
    return cleanDrawioTitle(name.trim().replace(FILE_SUFFIX, ''));
}

export function parseDrawioXml(raw: string): DrawioReadResult {
    const xml = raw
        .replace(/^\uFEFF/, '')
        .trim()
        .replace(/^<\?xml[\s\S]*?\?>\s*/, '')
        .replaceAll('\r\n', '\n');
    if (!/^<(?:mxfile|mxGraphModel)[\s>]/.test(xml)) return { error: 'none' };
    if (new TextEncoder().encode(xml).length > DRAWIO_MAX_XML_BYTES) return { error: 'tooLarge' };
    return { xml };
}

/** Reads a `.drawio` file, or the diagram source draw.io keeps inside an exported SVG. */
export async function readDrawioFile(file: File): Promise<DrawioReadResult> {
    const text = await file.text();
    if (!/\.svg$/i.test(file.name)) return parseDrawioXml(text);
    const svg = new DOMParser().parseFromString(text, 'image/svg+xml').documentElement;
    return parseDrawioXml(svg.getAttribute('content') ?? '');
}

/** An empty fence is a diagram that has not been chosen yet; other text must be a readable diagram. */
export function drawioBlockFromFence(text: string, title: unknown) {
    const parsed = text.trim() ? parseDrawioXml(text) : { xml: '' };
    if ('error' in parsed) return null;
    return { type: 'drawioBlock', attrs: { title: cleanDrawioTitle(title), xml: parsed.xml } };
}
