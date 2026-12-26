import { DEFAULT_SIZE, newId, type Point, type WhiteboardElement } from './elements';

/** The address when it is a web page, and nothing for anything a click should not open. */
export function webAddress(value: unknown): string | null {
    if (typeof value !== 'string' || !/^https?:\/\/\S+$/i.test(value.trim())) return null;
    try {
        return new URL(value.trim()).href.slice(0, 2000);
    } catch {
        return null;
    }
}

export function hostOf(href: string | undefined): string {
    const address = webAddress(href);
    return address ? new URL(address).host.replace(/^www\./, '') : '';
}

/** A name for the link made from its address: the last part of the path that says something. */
function nameOf(href: string): string {
    const url = new URL(href);
    const part = url.pathname.split('/').filter(Boolean).at(-1);
    if (!part) return hostOf(href);
    let name = part;
    try {
        name = decodeURIComponent(part);
    } catch {
        // A stray percent sign: show the address as it is.
    }
    return name.replace(/\.(html?|php|aspx?)$/i, '').replace(/[-_+]+/g, ' ');
}

export function linkElement(href: string, name: string, at: Point): WhiteboardElement {
    return {
        id: newId('link'),
        type: 'link',
        ...DEFAULT_SIZE.link,
        x: Math.round(at.x - DEFAULT_SIZE.link.w / 2),
        y: Math.round(at.y - DEFAULT_SIZE.link.h / 2),
        href,
        text: name.trim() || nameOf(href),
    };
}
