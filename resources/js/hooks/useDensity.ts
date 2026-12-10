import { router, usePage } from '@inertiajs/react';
import { useCallback, useEffect, useState } from 'react';
import type { DensityMode, SharedPageProps } from '@/types/auth';

function applyDocumentDensity(mode: DensityMode) {
    if (typeof document === 'undefined') return;
    document.documentElement.classList.toggle('density-compact', mode === 'compact');
}

function readDensityCookie(): DensityMode | null {
    if (typeof document === 'undefined') return null;
    const match = document.cookie.match(/(?:^|;\s*)density=([^;]+)/);
    const val = match ? decodeURIComponent(match[1]) : null;
    return val === 'compact' || val === 'comfortable' ? val : null;
}

export function useDensity() {
    const page = usePage<SharedPageProps>();
    const serverDensity: DensityMode =
        page.props?.uiDensity === 'compact' || page.props?.auth?.user?.ui_density === 'compact'
            ? 'compact'
            : 'comfortable';

    const [density, setLocalDensity] = useState<DensityMode>(() => {
        const cookieVal = readDensityCookie();
        return cookieVal ?? serverDensity;
    });

    useEffect(() => {
        const next =
            page.props?.uiDensity ?? page.props?.auth?.user?.ui_density ?? readDensityCookie() ?? 'comfortable';
        const resolved: DensityMode = next === 'compact' ? 'compact' : 'comfortable';
        setLocalDensity(resolved);
        applyDocumentDensity(resolved);
    }, [page.props?.uiDensity, page.props?.auth?.user?.ui_density]);

    const setDensity = useCallback((next: DensityMode) => {
        setLocalDensity(next);
        applyDocumentDensity(next);
        if (typeof document !== 'undefined') {
            document.cookie = `density=${encodeURIComponent(next)};path=/;max-age=${60 * 60 * 24 * 365};SameSite=Lax`;
        }
        router.patch(
            '/profile/density',
            { density: next },
            {
                preserveScroll: true,
                preserveState: true,
            },
        );
    }, []);

    const toggleDensity = useCallback(() => {
        setDensity(density === 'compact' ? 'comfortable' : 'compact');
    }, [density, setDensity]);

    return {
        density,
        isCompact: density === 'compact',
        setDensity,
        toggleDensity,
    };
}
