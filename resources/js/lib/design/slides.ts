import type { DesignDocument, DesignElement, DesignPage, NewElement } from '@/types/design';
import type { PaperSize } from './presets';

export const SLIDE_SIZES: PaperSize[] = [
    { key: 'slides_wide', width: 1280, height: 720, unit: 'px' },
    { key: 'slides_16_10', width: 1152, height: 720, unit: 'px' },
    { key: 'slides_standard', width: 960, height: 720, unit: 'px' },
];

export const SLIDE_LAYOUTS = ['title', 'section', 'content', 'columns', 'image', 'blank'] as const;
export type SlideLayout = (typeof SLIDE_LAYOUTS)[number];

export type SlideWords = Record<'title' | 'subtitle' | 'heading' | 'point', string>;

type Look = Pick<NewElement, 'font' | 'color' | 'weight'>;

/** How the titles and the other texts of a deck look, so a new slide matches the ones before it. */
export function looksOf(document: DesignDocument): { title: Look; body: Look } {
    const texts = document.pages
        .flatMap((page) => page.elements)
        .filter((element) => element.type === 'text' && !element.hidden && !element.locked);
    const look = (element: DesignElement | undefined, weight: number): Look => ({
        font: element?.font,
        color: element?.color,
        weight: element?.weight ?? weight,
    });
    const bySize = [...texts].sort((a, b) => (b.size ?? 0) - (a.size ?? 0));
    const byLength = [...texts].sort((a, b) => (b.text ?? '').length - (a.text ?? '').length);
    const [title] = bySize;
    return {
        title: look(title, title ? 400 : 700),
        body: look(
            byLength.find((element) => element !== title),
            400,
        ),
    };
}

/** The elements a new slide starts with. */
export function layoutElements(
    layout: SlideLayout,
    { w, h }: { w: number; h: number },
    words: SlideWords,
    looks: { title: Look; body: Look },
): NewElement[] {
    const left = w * 0.07;
    const wide = w - left * 2;
    const text = (
        kind: 'title' | 'body',
        content: string,
        x: number,
        y: number,
        width: number,
        size: number,
        extra: Partial<NewElement> = {},
    ): NewElement => ({
        type: 'text',
        text: content,
        x,
        y,
        w: width,
        size: Math.round(h * size),
        ...Object.fromEntries(Object.entries(looks[kind]).filter(([, value]) => value !== undefined)),
        ...extra,
    });
    const heading = text('title', words.heading, left, h * 0.08, wide, 0.07);
    const points = (x: number, width: number) =>
        text('body', [words.point, words.point, words.point].join('\n'), x, h * 0.27, width, 0.045, {
            list: 'bullet',
            line_height: 1.5,
        });
    switch (layout) {
        case 'title':
            return [
                text('title', words.title, left, h * 0.36, wide, 0.09, { align: 'center' }),
                text('body', words.subtitle, left, h * 0.54, wide, 0.045, { align: 'center' }),
            ];
        case 'section':
            return [
                text('title', words.heading, left, h * 0.42, wide, 0.08),
                text('body', words.subtitle, left, h * 0.57, wide, 0.045),
            ];
        case 'content':
            return [heading, points(left, wide)];
        case 'columns':
            return [heading, points(left, wide * 0.47), points(left + wide * 0.53, wide * 0.47)];
        case 'image':
            return [
                heading,
                points(left, wide * 0.44),
                { type: 'image', shape: 'rect', x: left + wide * 0.5, y: h * 0.27, w: wide * 0.5, h: h * 0.62 },
            ];
        case 'blank':
            return [];
    }
}

/** A page for the `add_page` operation. */
export function newSlide(id: string, elements: NewElement[], background?: DesignPage['background']) {
    return { id, background, elements: elements.map((element) => ({ ...element, id: '' })) };
}

/** `4:07`, or `1:02:09` for long talks. */
export function clockText(seconds: number): string {
    const [hours, minutes, rest] = [Math.floor(seconds / 3600), Math.floor(seconds / 60) % 60, seconds % 60];
    const two = (value: number) => String(value).padStart(2, '0');
    return hours > 0 ? `${hours}:${two(minutes)}:${two(rest)}` : `${minutes}:${two(rest)}`;
}
