import { type TranslationKey, translateIn } from '@/i18n';
import { stripDiacritics } from '@/lib/utils';

export interface SearchableCommand {
    id?: string;
    titleKey: TranslationKey;
    descriptionKey: TranslationKey;
    keywords?: string[];
    shortcut?: string;
}

const fold = (value: string) => stripDiacritics(value).toLowerCase();

/**
 * Matches in both interface languages and without diacritics, so "/bang" and "/table" both find a table.
 * Name matches come before matches that only hit the description.
 */
export function searchCommands<T extends SearchableCommand>(items: T[], query: string): T[] {
    const words = fold(query).split(/\s+/).filter(Boolean);
    if (words.length === 0) return items;
    const phrase = words.join(' ');
    const rank = (item: T): number => {
        const titles = (['vi', 'en'] as const).map((locale) => fold(translateIn(locale, item.titleKey)));
        const names = [...titles, ...(item.keywords ?? []).map(fold)];
        if (names.some((name) => name.startsWith(phrase))) return 0;
        if (names.some((name) => name.split(/\s+/).some((part) => part.startsWith(phrase)))) return 1;
        const haystack = [
            ...names,
            fold(translateIn('vi', item.descriptionKey)),
            fold(translateIn('en', item.descriptionKey)),
            fold(item.shortcut ?? ''),
        ].join(' ');
        return words.every((word) => haystack.includes(word)) ? 2 : -1;
    };
    return items
        .map((item) => ({ item, score: rank(item) }))
        .filter(({ score }) => score >= 0)
        .sort((a, b) => a.score - b.score)
        .map(({ item }) => item);
}

const RECENT_KEY = 'compasify.docs.recentBlocks';
const RECENT_LIMIT = 4;

export function readRecentCommandIds(): string[] {
    try {
        const stored: unknown = JSON.parse(localStorage.getItem(RECENT_KEY) ?? '[]');
        return Array.isArray(stored) ? stored.filter((id): id is string => typeof id === 'string') : [];
    } catch {
        return [];
    }
}

export function rememberCommandId(id: string): void {
    try {
        const next = [id, ...readRecentCommandIds().filter((other) => other !== id)].slice(0, RECENT_LIMIT);
        localStorage.setItem(RECENT_KEY, JSON.stringify(next));
    } catch {
        // Recently used blocks are a convenience; a full or blocked storage must not stop the insert.
    }
}

/** Recently used commands first, each listed once. */
export function splitRecent<T extends SearchableCommand>(items: T[]): { recent: T[]; rest: T[] } {
    const recent = readRecentCommandIds().flatMap((id) => items.filter((item) => item.id === id));
    return { recent, rest: items.filter((item) => !recent.includes(item)) };
}
