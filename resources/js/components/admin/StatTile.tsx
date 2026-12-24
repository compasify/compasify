import { Link } from '@inertiajs/react';
import type { ComponentType, ReactNode } from 'react';
import { cn } from '@/lib/utils';

const TILE = 'rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-4 text-left';

const TILE_ACTION =
    'flex cursor-pointer flex-col items-stretch justify-start transition-colors hover:border-[var(--accent-primary)]/50 focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:outline-none';

/** A headline number on an overview page. Give it `href` or `onClick` when it leads to the matching list. */
export function StatTile({
    icon: Icon,
    label,
    value,
    hint,
    href,
    onClick,
    'data-testid': testId,
}: {
    icon?: ComponentType<{ className?: string }>;
    label: ReactNode;
    value: ReactNode;
    hint?: ReactNode;
    href?: string;
    onClick?: () => void;
    'data-testid'?: string;
}) {
    const content = (
        <>
            <span className="flex items-center justify-between gap-2 text-xs font-medium text-[var(--text-muted)]">
                {label}
                {Icon && <Icon className="size-4 shrink-0 text-[var(--accent-fg)]" />}
            </span>
            <span className="mt-2 block text-2xl font-semibold text-[var(--text-primary)] tabular-nums">{value}</span>
            {hint && <span className="mt-1 block text-[11px] text-[var(--text-muted)]">{hint}</span>}
        </>
    );
    if (href) {
        return (
            <Link href={href} className={cn(TILE, TILE_ACTION)} data-testid={testId}>
                {content}
            </Link>
        );
    }
    if (!onClick) {
        return (
            <div className={TILE} data-testid={testId}>
                {content}
            </div>
        );
    }
    return (
        <button type="button" onClick={onClick} className={cn(TILE, TILE_ACTION)} data-testid={testId}>
            {content}
        </button>
    );
}
