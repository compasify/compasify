import { cva, type VariantProps } from 'class-variance-authority';
import * as React from 'react';
import { cn } from '@/lib/utils';

const badgeVariants = cva(
    'inline-flex items-center gap-1 rounded px-2 py-0.5 text-xs font-semibold transition-colors',
    {
        variants: {
            variant: {
                default: 'bg-[var(--bg-subtle)] text-[var(--text-secondary)]',
                primary: 'bg-[var(--status-in-progress-bg)] text-[var(--status-in-progress-fg)]',
                success: 'bg-[var(--status-done-bg)] text-[var(--status-done-fg)]',
                warning: 'bg-[var(--warning-bg)] text-[var(--warning-fg)]',
                danger: 'bg-[var(--danger-bg)] text-[var(--danger-fg)]',
                outline: 'border border-[var(--border-default)] text-[var(--text-secondary)]',
            },
        },
        defaultVariants: {
            variant: 'default',
        },
    },
);

export interface BadgeProps extends React.HTMLAttributes<HTMLSpanElement>, VariantProps<typeof badgeVariants> {}

export function Badge({ className, variant, ...props }: BadgeProps) {
    return <span className={cn(badgeVariants({ variant }), className)} {...props} />;
}
