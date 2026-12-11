import { clsx, type ClassValue } from 'clsx';
import { twMerge } from 'tailwind-merge';

export function cn(...inputs: ClassValue[]) {
    return twMerge(clsx(inputs));
}

export function getInitials(name?: string | null): string {
    if (!name) return '?';
    const parts = name.trim().split(/\s+/);
    if (parts.length === 1) return parts[0].slice(0, 2).toUpperCase();
    return `${parts[0][0] ?? ''}${parts[parts.length - 1][0] ?? ''}`.toUpperCase();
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
