import { usePage } from '@inertiajs/react';
import { useCallback } from 'react';
import type { Locale, SharedPageProps } from '@/types/auth';
import { en, type TranslationDict } from './en';
import { vi } from './vi';

const dictionaries: Record<Locale, TranslationDict> = { en, vi };

type NestedKeyOf<T> = {
    [K in keyof T & string]: T[K] extends Record<string, unknown> ? `${K}.${NestedKeyOf<T[K]>}` : K;
}[keyof T & string];

export type TranslationKey = NestedKeyOf<TranslationDict>;

function resolveKey(obj: Record<string, unknown>, path: string): string {
    const parts = path.split('.');
    let current: unknown = obj;
    for (const part of parts) {
        if (current && typeof current === 'object' && part in current) {
            current = (current as Record<string, unknown>)[part];
        } else {
            return path;
        }
    }
    return typeof current === 'string' ? current : path;
}

/** Text in a chosen language, for matching what people type in either language. */
export function translateIn(locale: Locale, key: TranslationKey): string {
    return resolveKey(dictionaries[locale] as unknown as Record<string, unknown>, key);
}

export function useTranslation() {
    const page = usePage<SharedPageProps>();
    const locale: Locale = page.props?.locale === 'vi' ? 'vi' : 'en';
    const dict = dictionaries[locale] ?? en;

    const t = useCallback(
        (key: TranslationKey, params?: Record<string, string | number>): string => {
            let text = resolveKey(dict as unknown as Record<string, unknown>, key);
            if (params) {
                for (const [k, v] of Object.entries(params)) {
                    text = text.replaceAll(`{${k}}`, String(v));
                }
            }
            return text;
        },
        [dict],
    );

    return { t, locale };
}
