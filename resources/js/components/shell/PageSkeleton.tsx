import { router } from '@inertiajs/react';
import { useEffect, useRef, useState } from 'react';
import { Skeleton } from '@/components/ui/skeleton';
import { useTranslation } from '@/i18n';

export function PageSkeleton() {
    const { t } = useTranslation();
    const [visible, setVisible] = useState(false);
    const timerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

    useEffect(() => {
        const removeStart = router.on('start', (event) => {
            if (event.detail.visit.prefetch) return;
            if (timerRef.current) clearTimeout(timerRef.current);
            timerRef.current = setTimeout(() => {
                setVisible(true);
            }, 120);
        });

        const clearLoading = () => {
            if (timerRef.current) {
                clearTimeout(timerRef.current);
                timerRef.current = null;
            }
            setVisible(false);
        };

        const removeFinish = router.on('finish', clearLoading);
        const removeCancel = router.on('cancel', clearLoading);

        return () => {
            removeStart();
            removeFinish();
            removeCancel();
            if (timerRef.current) clearTimeout(timerRef.current);
        };
    }, []);

    if (!visible) return null;

    return (
        <div
            aria-live="polite"
            aria-label={t('common.loadingPage')}
            data-testid="page-skeleton-loader"
            className="pointer-events-none fixed inset-x-0 top-14 z-40"
        >
            <div className="h-0.5 w-full overflow-hidden bg-[var(--accent-subtle)]">
                <div className="h-full w-1/3 animate-pulse bg-[var(--accent-primary)]" />
            </div>
            <div className="mx-auto mt-3 flex max-w-6xl items-center gap-3 px-6 opacity-80">
                <Skeleton className="h-3 w-28" />
                <Skeleton className="h-3 w-16" />
            </div>
        </div>
    );
}
