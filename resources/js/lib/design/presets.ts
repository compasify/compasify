import type { DesignUnit, NewElement } from '@/types/design';

export interface PaperSize {
    key: string;
    width: number;
    height: number;
    unit: DesignUnit;
}

/** Sizes in the unit people know them by. */
export const PAPER_SIZES: { group: 'print' | 'social' | 'screen'; sizes: PaperSize[] }[] = [
    {
        group: 'print',
        sizes: [
            { key: 'a4', width: 210, height: 297, unit: 'mm' },
            { key: 'a4_landscape', width: 297, height: 210, unit: 'mm' },
            { key: 'a3', width: 297, height: 420, unit: 'mm' },
            { key: 'a5', width: 148, height: 210, unit: 'mm' },
            { key: 'a6', width: 105, height: 148, unit: 'mm' },
            { key: 'letter', width: 8.5, height: 11, unit: 'in' },
            { key: 'poster', width: 18, height: 24, unit: 'in' },
            { key: 'business_card', width: 90, height: 54, unit: 'mm' },
            { key: 'trifold', width: 297, height: 210, unit: 'mm' },
            { key: 'certificate', width: 297, height: 210, unit: 'mm' },
            { key: 'banner', width: 800, height: 2000, unit: 'mm' },
        ],
    },
    {
        group: 'social',
        sizes: [
            { key: 'post_portrait', width: 1080, height: 1350, unit: 'px' },
            { key: 'post_square', width: 1080, height: 1080, unit: 'px' },
            { key: 'story', width: 1080, height: 1920, unit: 'px' },
            { key: 'facebook_cover', width: 1640, height: 624, unit: 'px' },
            { key: 'youtube_thumbnail', width: 1280, height: 720, unit: 'px' },
        ],
    },
    {
        group: 'screen',
        sizes: [
            { key: 'slides', width: 1920, height: 1080, unit: 'px' },
            { key: 'infographic', width: 800, height: 2000, unit: 'px' },
            { key: 'logo', width: 500, height: 500, unit: 'px' },
        ],
    },
];

export const DEFAULT_COLORS = [
    '#000000', '#374151', '#6b7280', '#d1d5db', '#f3f4f6', '#ffffff',
    '#7f1d1d', '#dc2626', '#f97316', '#f59e0b', '#fde68a', '#fff7ed',
    '#14532d', '#16a34a', '#0d9488', '#5eead4', '#dcfce7', '#f0fdfa',
    '#1e3a8a', '#2563eb', '#0ea5e9', '#7c3aed', '#db2777', '#fce7f3',
]; // prettier-ignore

export const PALETTES = [
    ['#1f2937', '#f97316', '#fde68a', '#fff7ed', '#ffffff'],
    ['#14213d', '#fca311', '#e5e5e5', '#ffffff', '#000000'],
    ['#264653', '#2a9d8f', '#e9c46a', '#f4a261', '#e76f51'],
    ['#3d405b', '#e07a5f', '#81b29a', '#f2cc8f', '#f4f1de'],
    ['#0b3c49', '#731963', '#fffdfd', '#e7e7e7', '#16bac5'],
    ['#2b2d42', '#8d99ae', '#edf2f4', '#ef233c', '#d90429'],
    ['#606c38', '#283618', '#fefae0', '#dda15e', '#bc6c25'],
    ['#22223b', '#4a4e69', '#9a8c98', '#c9ada7', '#f2e9e4'],
    ['#003049', '#d62828', '#f77f00', '#fcbf49', '#eae2b7'],
    ['#10002b', '#5a189a', '#c77dff', '#e0aaff', '#ffffff'],
];

/** Ready pairs of texts; sizes are parts of the short side of the page. */
export const TEXT_PAIRS: { key: string; elements: NewElement[] }[] = [
    {
        key: 'editorial',
        elements: [
            { type: 'text', text: 'Playfair', font: 'Playfair Display', weight: 900, size: 0.11 },
            { type: 'text', text: 'Inter', font: 'Inter', size: 0.03 },
        ],
    },
    {
        key: 'strong',
        elements: [
            { type: 'text', text: 'Anton', font: 'Anton', size: 0.14, uppercase: true },
            { type: 'text', text: 'Be Vietnam Pro', font: 'Be Vietnam Pro', weight: 500, size: 0.03 },
        ],
    },
    {
        key: 'elegant',
        elements: [
            { type: 'text', text: 'Cormorant', font: 'Cormorant Garamond', italic: true, size: 0.11 },
            {
                type: 'text',
                text: 'Josefin Sans',
                font: 'Josefin Sans',
                size: 0.026,
                uppercase: true,
                letter_spacing: 0.16,
            },
        ],
    },
    {
        key: 'friendly',
        elements: [
            { type: 'text', text: 'Pacifico', font: 'Pacifico', size: 0.1 },
            { type: 'text', text: 'Quicksand', font: 'Quicksand', weight: 700, size: 0.032 },
        ],
    },
    {
        key: 'technical',
        elements: [
            { type: 'text', text: 'Space Grotesk', font: 'Space Grotesk', weight: 700, size: 0.08 },
            { type: 'text', text: 'JetBrains Mono', font: 'JetBrains Mono', size: 0.024 },
        ],
    },
];

export const FILTERS: { key: string; filter: Record<string, number | [string, string]> }[] = [
    { key: 'vivid', filter: { contrast: 15, saturation: 35 } },
    { key: 'warm', filter: { warmth: 35, contrast: 5, saturation: 10 } },
    { key: 'cool', filter: { warmth: -35, brightness: 5 } },
    { key: 'faded', filter: { fade: 40, saturation: -20 } },
    { key: 'mono', filter: { saturation: -100, contrast: 10 } },
    { key: 'noir', filter: { saturation: -100, contrast: 45, vignette: 40 } },
    { key: 'vintage', filter: { sepia: 45, fade: 20, vignette: 30 } },
    { key: 'midnight', filter: { duotone: ['#0f172a', '#93c5fd'] } },
    { key: 'sunset', filter: { duotone: ['#581c87', '#fdba74'] } },
    { key: 'forest', filter: { duotone: ['#052e16', '#d9f99d'] } },
];
