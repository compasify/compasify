import { ChevronDown } from 'lucide-react';
import type { ComponentType, ReactNode } from 'react';
import { SettingsIcon } from '@/components/settings/SettingsPrimitives';
import { cn } from '@/lib/utils';

export interface SettingsOption<T extends string> {
    value: T;
    icon: ComponentType<{ className?: string }>;
    title: string;
    description: string;
    badge?: ReactNode;
    testId: string;
}

/** One choice out of a few that each need a sentence of explanation. Sits edge to edge in a `SettingsCard`. */
export function SettingsOptions<T extends string>({
    label,
    options,
    value,
    onChange,
    className,
}: {
    label: string;
    options: SettingsOption<T>[];
    value: T;
    onChange: (value: T) => void;
    className?: string;
}) {
    return (
        <div
            role="radiogroup"
            aria-label={label}
            className={cn('divide-y divide-[var(--border-subtle)] border-t border-[var(--border-subtle)]', className)}
        >
            {options.map((option) => {
                const selected = option.value === value;
                return (
                    <button
                        key={option.value}
                        type="button"
                        role="radio"
                        aria-checked={selected}
                        data-testid={option.testId}
                        onClick={() => onChange(option.value)}
                        className="flex w-full cursor-pointer items-center gap-3 px-5 py-3.5 text-left transition-colors hover:bg-[var(--bg-surface)] focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:outline-none focus-visible:ring-inset"
                    >
                        <SettingsIcon
                            icon={option.icon}
                            className={selected ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]' : undefined}
                        />
                        <span className="min-w-0 flex-1">
                            <span className="flex flex-wrap items-center gap-2 text-sm font-medium text-[var(--text-primary)]">
                                {option.title}
                                {option.badge}
                            </span>
                            <span className="mt-0.5 block text-xs text-[var(--text-muted)]">{option.description}</span>
                        </span>
                        <span
                            aria-hidden="true"
                            className={cn(
                                'size-4 shrink-0 rounded-full bg-[var(--bg-canvas)]',
                                selected
                                    ? 'border-[5px] border-[var(--accent-primary)]'
                                    : 'border border-[var(--border-strong)]',
                            )}
                        />
                    </button>
                );
            })}
        </div>
    );
}

/** A captioned part of a long `SettingsCard`, separated from the part above by a hairline. */
export function SettingsGroup({
    title,
    description,
    className,
    children,
}: {
    title: ReactNode;
    description?: ReactNode;
    className?: string;
    children: ReactNode;
}) {
    return (
        <section className={cn('space-y-4 border-t border-[var(--border-subtle)] px-5 py-4', className)}>
            <div>
                <h3 className="text-xs font-semibold text-[var(--text-primary)]">{title}</h3>
                {description && <p className="mt-1 text-xs text-[var(--text-muted)]">{description}</p>}
            </div>
            {children}
        </section>
    );
}

/** A part of a `SettingsCard` that stays closed until needed. */
export function SettingsDisclosure({
    title,
    badges,
    children,
}: {
    title: ReactNode;
    badges?: ReactNode;
    children: ReactNode;
}) {
    return (
        <details className="group border-t border-[var(--border-subtle)]">
            <summary className="flex cursor-pointer list-none items-center justify-between gap-2 px-5 py-3.5 text-xs font-semibold text-[var(--text-primary)] transition-colors select-none hover:bg-[var(--bg-surface)] focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:outline-none focus-visible:ring-inset [&::-webkit-details-marker]:hidden">
                <span className="flex min-w-0 flex-wrap items-center gap-2">
                    {title}
                    {badges}
                </span>
                <ChevronDown className="size-4 shrink-0 text-[var(--text-muted)] transition-transform group-open:rotate-180" />
            </summary>
            {children}
        </details>
    );
}
