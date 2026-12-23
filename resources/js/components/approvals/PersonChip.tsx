import { X } from 'lucide-react';
import type { ReactNode } from 'react';
import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';

/** Someone, or a group or role, chosen for a step. */
export function PersonChip({
    name,
    icon,
    warning = false,
    onRemove,
}: {
    name: string;
    icon?: ReactNode;
    warning?: boolean;
    onRemove?: () => void;
}) {
    const { t } = useTranslation();
    return (
        <span
            className={cn(
                'inline-flex max-w-full min-w-0 items-center gap-1 rounded-full border px-2.5 py-0.5 text-xs',
                warning
                    ? 'border-[var(--warning-fg)]/30 bg-[var(--warning-bg)] text-[var(--warning-fg)]'
                    : 'border-[var(--border-default)] bg-[var(--bg-surface)] text-[var(--text-primary)]',
            )}
        >
            {icon}
            <span className="truncate">{name}</span>
            {onRemove && (
                <button
                    type="button"
                    onClick={onRemove}
                    className="-mr-1.5 inline-flex size-5 shrink-0 cursor-pointer items-center justify-center rounded-full text-[var(--text-muted)] hover:text-[var(--danger-fg)] focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:outline-none max-sm:size-11"
                    aria-label={t('approvalReview.removeReviewer', { name })}
                >
                    <X className="h-3 w-3" />
                </button>
            )}
        </span>
    );
}
