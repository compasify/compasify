import { router, usePage } from '@inertiajs/react';
import { useCallback, useEffect, useState } from 'react';
import type { SharedPageProps, ThemeMode } from '@/types/auth';

function resolveEffectiveTheme(mode: ThemeMode): 'light' | 'dark' {
    if (mode === 'dark') return 'dark';
    if (mode === 'light') return 'light';
    if (typeof window !== 'undefined' && window.matchMedia('(prefers-color-scheme: dark)').matches) {
        return 'dark';
    }
    return 'light';
}

function applyDocumentTheme(mode: ThemeMode) {
    if (typeof document === 'undefined') return;
    const effective = resolveEffectiveTheme(mode);
    document.documentElement.classList.toggle('dark', effective === 'dark');
}

export function useTheme() {
    const page = usePage<SharedPageProps>();
    const serverTheme = page.props?.theme ?? 'system';
    const [theme, setLocalTheme] = useState<ThemeMode>(serverTheme);

    useEffect(() => {
        setLocalTheme(serverTheme);
        applyDocumentTheme(serverTheme);
    }, [serverTheme]);

    useEffect(() => {
        if (theme !== 'system' || typeof window === 'undefined') return;
        const mq = window.matchMedia('(prefers-color-scheme: dark)');
        const listener = () => applyDocumentTheme('system');
        mq.addEventListener('change', listener);
        return () => mq.removeEventListener('change', listener);
    }, [theme]);

    const setTheme = useCallback((next: ThemeMode) => {
        setLocalTheme(next);
        applyDocumentTheme(next);
        if (typeof document !== 'undefined') {
            document.cookie = `theme=${encodeURIComponent(next)};path=/;max-age=${60 * 60 * 24 * 365};SameSite=Lax`;
        }
        router.patch(
            '/profile/theme',
            { theme: next },
            {
                preserveScroll: true,
                preserveState: true,
            },
        );
    }, []);

    return {
        theme,
        effectiveTheme: resolveEffectiveTheme(theme),
        setTheme,
    };
}
