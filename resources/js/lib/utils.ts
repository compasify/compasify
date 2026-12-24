import { clsx, type ClassValue } from 'clsx';
import { twMerge } from 'tailwind-merge';

export function cn(...inputs: ClassValue[]) {
    return twMerge(clsx(inputs));
}

export function getInitials(name?: string | null): string {
    if (!name) return '?';
    // A company directory adds the office to the name, as in "An Nguyen (HN | Sales)".
    const person = name.replace(/\s*[([].*$/, '').trim() || name.trim();
    const parts = person.split(/\s+/);
    if (parts.length === 1) return parts[0].slice(0, 2).toUpperCase();
    return `${parts[0][0] ?? ''}${parts[parts.length - 1][0] ?? ''}`.toUpperCase();
}

/** The way this computer's keyboard shows a shortcut: `⌘⇧F` on a Mac, `Ctrl+Shift+F` elsewhere. */
export function shortcutLabel(key: string, shift = false): string {
    const mac = typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.platform);
    return mac ? `⌘${shift ? '⇧' : ''}${key}` : `Ctrl+${shift ? 'Shift+' : ''}${key}`;
}

const NON_DECOMPOSABLE_LATIN_MAP: Record<string, string> = {
    đ: 'd',
    Đ: 'd',
    ð: 'd',
    Ð: 'd',
    ł: 'l',
    Ł: 'l',
    ø: 'o',
    Ø: 'o',
    ß: 'ss',
    æ: 'ae',
    Æ: 'ae',
    œ: 'oe',
    Œ: 'oe',
    þ: 'th',
    Þ: 'th',
    ı: 'i',
};

export function stripDiacritics(value: string): string {
    return value
        .replace(/[đĐðÐłŁøØßæÆœŒþÞı]/g, (ch) => NON_DECOMPOSABLE_LATIN_MAP[ch] ?? ch)
        .normalize('NFD')
        .replace(/[\u0300-\u036f]/g, '');
}

export function slugify(value: string, maxLength = 48): string {
    return stripDiacritics(value)
        .toLowerCase()
        .replace(/[^a-z0-9]+/g, '-')
        .replace(/^-+|-+$/g, '')
        .slice(0, maxLength)
        .replace(/-+$/, '');
}
