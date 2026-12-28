import { Loader2 } from 'lucide-react';
import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';

/** Stands in for a design while its editor, file and drawing engine load, which can take seconds. */
export function DesignOpening({ isSlides = false, className }: { isSlides?: boolean; className?: string }) {
    const { t } = useTranslation();
    return (
        <div
            role="status"
            data-testid="design-opening"
            className={cn(
                'flex min-h-0 w-full flex-1 flex-col items-center justify-center gap-3 bg-[var(--bg-subtle)] text-sm text-[var(--text-secondary)]',
                className,
            )}
        >
            <Loader2 aria-hidden className="size-6 animate-spin text-[var(--accent-primary)]" />
            {t(isSlides ? 'common.loading' : 'interface.file.opening')}
        </div>
    );
}
