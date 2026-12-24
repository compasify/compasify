import type { ComponentType, HTMLAttributes, ReactNode } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card } from '@/components/ui/card';
import { Label } from '@/components/ui/label';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';

type IconType = ComponentType<{ className?: string }>;

/** The only `h1` of a settings page. Settings layouts that take `title` render it themselves. */
export function SettingsPageHeader({
    icon: Icon,
    title,
    subtitle,
    badges,
    actions,
}: {
    icon?: IconType;
    title: ReactNode;
    subtitle?: ReactNode;
    badges?: ReactNode;
    actions?: ReactNode;
}) {
    return (
        <header className="mb-6 flex flex-wrap items-start justify-between gap-x-4 gap-y-3 border-b border-[var(--border-subtle)] pb-5">
            <div className="min-w-0 flex-1 basis-72 space-y-1">
                <div className="flex flex-wrap items-center gap-2">
                    <h1 className="flex min-w-0 items-center gap-2 text-xl font-semibold tracking-tight text-[var(--text-primary)]">
                        {Icon && <Icon className="size-5 shrink-0 text-[var(--accent-fg)]" />}
                        <span className="min-w-0 wrap-anywhere">{title}</span>
                    </h1>
                    {badges}
                </div>
                {subtitle && <p className="text-sm text-[var(--text-muted)]">{subtitle}</p>}
            </div>
            {actions && <div className="flex flex-wrap items-center gap-2">{actions}</div>}
        </header>
    );
}

/** One group of settings. Children sit edge to edge: use `SettingsBody` for forms and `SettingsRows` for lists. */
export function SettingsCard({
    title,
    count,
    badges,
    description,
    action,
    danger = false,
    className,
    children,
    ...props
}: Omit<HTMLAttributes<HTMLDivElement>, 'title'> & {
    title?: ReactNode;
    count?: number;
    badges?: ReactNode;
    description?: ReactNode;
    action?: ReactNode;
    danger?: boolean;
}) {
    return (
        <Card className={cn('overflow-hidden', danger && 'border-[var(--danger-fg)]/40', className)} {...props}>
            {(title || action) && (
                <div className="flex flex-wrap items-center justify-between gap-3 px-5 py-4">
                    <div className="min-w-0 flex-1 basis-40">
                        {title && (
                            <h2
                                className={cn(
                                    'flex flex-wrap items-center gap-2 text-sm font-semibold',
                                    danger ? 'text-[var(--danger-fg)]' : 'text-[var(--text-primary)]',
                                )}
                            >
                                {title}
                                {count !== undefined && <Badge>{count}</Badge>}
                                {badges}
                            </h2>
                        )}
                        {description && <p className="mt-1 text-xs text-[var(--text-muted)]">{description}</p>}
                    </div>
                    {action && <div className="flex flex-wrap items-center gap-2">{action}</div>}
                </div>
            )}
            {children}
        </Card>
    );
}

/** Padded area of a `SettingsCard` for fields, notes and free content. */
export function SettingsBody({ className, ...props }: HTMLAttributes<HTMLDivElement>) {
    return <div className={cn('space-y-4 px-5 pb-5', className)} {...props} />;
}

/** Column captions above `SettingsRows`. Pass the same `lg:grid lg:grid-cols-[…]` classes to every row. */
export function SettingsColumns({ className, ...props }: HTMLAttributes<HTMLDivElement>) {
    return (
        <div
            aria-hidden="true"
            className={cn(
                'hidden border-t border-[var(--border-subtle)] bg-[var(--bg-surface)] px-5 py-2 text-xs font-medium text-[var(--text-muted)]',
                className,
            )}
            {...props}
        />
    );
}

export function SettingsRows({ className, ...props }: HTMLAttributes<HTMLUListElement>) {
    return (
        <ul
            className={cn('divide-y divide-[var(--border-subtle)] border-t border-[var(--border-subtle)]', className)}
            {...props}
        />
    );
}

/** A list item: icon tile, name with short facts beside it, details below, controls on the right. */
export function SettingsRow({
    icon: Icon,
    media,
    title,
    meta,
    description,
    inactive = false,
    actions,
    className,
    children,
    ...props
}: Omit<HTMLAttributes<HTMLLIElement>, 'title'> & {
    icon?: IconType;
    /** Replaces the icon tile, for avatars and logos. */
    media?: ReactNode;
    title: ReactNode;
    meta?: ReactNode;
    description?: ReactNode;
    inactive?: boolean;
    actions?: ReactNode;
}) {
    return (
        <li className={cn('px-5 py-3.5 transition-colors hover:bg-[var(--bg-surface)]', className)} {...props}>
            <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-3">
                <div className={cn('flex min-w-0 flex-1 basis-60 items-center gap-3', inactive && 'opacity-60')}>
                    {media ?? (Icon && <SettingsIcon icon={Icon} />)}
                    <div className="min-w-0 flex-1">
                        <div className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1 text-sm font-medium text-[var(--text-primary)]">
                            <span className="min-w-0 wrap-anywhere">{title}</span>
                            {meta}
                        </div>
                        {description && (
                            <div className="mt-0.5 text-xs text-[var(--text-muted)] wrap-anywhere">{description}</div>
                        )}
                    </div>
                </div>
                {actions && <div className="flex flex-wrap items-center gap-2">{actions}</div>}
            </div>
            {children}
        </li>
    );
}

export function SettingsIcon({ icon: Icon, className }: { icon: IconType; className?: string }) {
    return (
        <span
            className={cn(
                'flex size-9 shrink-0 items-center justify-center rounded-md bg-[var(--bg-subtle)] text-[var(--text-secondary)]',
                className,
            )}
        >
            <Icon className="size-4" />
        </span>
    );
}

/** An on/off setting. Stack several directly inside a `SettingsCard`; each draws its own top divider. Pass `border-t-0` to the first one in a card without a title. */
export function SettingsToggle({
    id,
    icon: Icon,
    label,
    badges,
    description,
    checked,
    disabled,
    onCheckedChange,
    className,
    children,
    'data-testid': testId,
}: {
    id: string;
    icon?: IconType;
    label: ReactNode;
    badges?: ReactNode;
    description?: ReactNode;
    checked: boolean;
    disabled?: boolean;
    onCheckedChange: (checked: boolean) => void;
    className?: string;
    /** Shown under the text, for a note or for fields that depend on the switch. */
    children?: ReactNode;
    'data-testid'?: string;
}) {
    return (
        <div className={cn('border-t border-[var(--border-subtle)] px-5 py-3.5', className)}>
            <div className="flex items-center justify-between gap-4">
                <div className="flex min-w-0 items-center gap-3">
                    {Icon && <SettingsIcon icon={Icon} />}
                    <div className="min-w-0">
                        <div className="flex flex-wrap items-center gap-2">
                            <Label
                                htmlFor={id}
                                className="text-sm font-medium tracking-normal text-[var(--text-primary)]"
                            >
                                {label}
                            </Label>
                            {badges}
                        </div>
                        {description && (
                            <p id={`${id}-description`} className="mt-0.5 text-xs text-[var(--text-muted)]">
                                {description}
                            </p>
                        )}
                    </div>
                </div>
                <Switch
                    id={id}
                    checked={checked}
                    disabled={disabled}
                    onCheckedChange={onCheckedChange}
                    aria-describedby={description ? `${id}-description` : undefined}
                    data-testid={testId}
                    className="shrink-0 disabled:pointer-events-none disabled:opacity-50"
                />
            </div>
            {children && <div className="mt-3 space-y-3">{children}</div>}
        </div>
    );
}

export function SettingsField({
    id,
    label,
    hint,
    error,
    className,
    children,
}: {
    id?: string;
    label: ReactNode;
    hint?: ReactNode;
    error?: string;
    className?: string;
    children: ReactNode;
}) {
    return (
        <div className={cn('min-w-0 space-y-1.5', className)}>
            <Label htmlFor={id}>{label}</Label>
            {children}
            {hint && <p className="text-xs text-[var(--text-muted)]">{hint}</p>}
            {error && (
                <p role="alert" className="text-xs text-[var(--danger-fg)]">
                    {error}
                </p>
            )}
        </div>
    );
}

const NOTE_TONES = {
    neutral: 'bg-[var(--bg-subtle)] text-[var(--text-secondary)]',
    success: 'bg-[var(--success-bg)] text-[var(--success-fg)]',
    warning: 'bg-[var(--warning-bg)] text-[var(--warning-fg)]',
    danger: 'bg-[var(--danger-bg)] text-[var(--danger-fg)]',
} as const;

/** One or two sentences the reader needs before acting. Not for repeating what a switch already shows. */
export function SettingsNote({
    icon: Icon,
    tone = 'neutral',
    className,
    children,
    ...props
}: HTMLAttributes<HTMLDivElement> & { icon?: IconType; tone?: keyof typeof NOTE_TONES }) {
    return (
        <div
            className={cn('flex items-start gap-2 rounded-md px-3 py-2 text-xs', NOTE_TONES[tone], className)}
            {...props}
        >
            {Icon && <Icon className="mt-px size-3.5 shrink-0" />}
            <div className="min-w-0 flex-1">{children}</div>
        </div>
    );
}

/** Footer of a `SettingsCard`; `SettingsSaveBar` is the usual content. */
export function SettingsFooter({ className, ...props }: HTMLAttributes<HTMLDivElement>) {
    return (
        <div
            className={cn(
                'flex flex-wrap items-center justify-end gap-2 border-t border-[var(--border-subtle)] bg-[var(--bg-surface)] px-5 py-3',
                className,
            )}
            {...props}
        />
    );
}

/** Save footer of a form: always bottom right, off until something changed. */
export function SettingsSaveBar({
    dirty,
    processing = false,
    disabled = false,
    onDiscard,
    onSave,
    saveLabel,
    children,
    'data-testid': testId,
}: {
    dirty: boolean;
    processing?: boolean;
    disabled?: boolean;
    onDiscard?: () => void;
    /** Leave out inside a `<form>`: the button then submits it. */
    onSave?: () => void;
    saveLabel?: ReactNode;
    /** Extra buttons, placed before Save. */
    children?: ReactNode;
    'data-testid'?: string;
}) {
    const { t } = useTranslation();
    return (
        <SettingsFooter>
            {dirty && (
                <span className="mr-auto text-xs text-[var(--text-muted)]">
                    {t('systemSettings.actions.unsavedHint')}
                </span>
            )}
            {dirty && onDiscard && (
                <Button type="button" size="sm" variant="ghost" onClick={onDiscard} disabled={processing}>
                    {t('systemSettings.actions.discard')}
                </Button>
            )}
            {children}
            <Button
                type={onSave ? 'button' : 'submit'}
                size="sm"
                onClick={onSave}
                disabled={!dirty || processing || disabled}
                data-testid={testId}
            >
                {processing ? t('common.saving') : (saveLabel ?? t('common.save'))}
            </Button>
        </SettingsFooter>
    );
}

/** Wraps a plain `<table>` and styles its cells, so cells need classes only for width and alignment. */
export function SettingsTable({ className, children, ...props }: HTMLAttributes<HTMLDivElement>) {
    return (
        <div
            className={cn(
                'overflow-x-auto border-t border-[var(--border-subtle)] scrollbar-thin',
                '[&_table]:w-full [&_table]:text-left [&_table]:text-sm',
                '[&_thead]:bg-[var(--bg-surface)] [&_th]:px-3 [&_th]:py-2 [&_th]:text-xs [&_th]:font-medium [&_th]:whitespace-nowrap [&_th]:text-[var(--text-muted)]',
                '[&_td]:px-3 [&_td]:py-3 [&_tbody_tr]:border-t [&_tbody_tr]:border-[var(--border-subtle)] [&_tbody_tr:hover]:bg-[var(--bg-surface)]',
                '[&_td:first-child]:pl-5 [&_td:last-child]:pr-5 [&_th:first-child]:pl-5 [&_th:last-child]:pr-5',
                className,
            )}
            {...props}
        >
            {children}
        </div>
    );
}

/** A short "nothing here" line inside a card. Use `EmptyState` when the whole page is empty. */
export function SettingsEmpty({ className, ...props }: HTMLAttributes<HTMLParagraphElement>) {
    return (
        <p
            className={cn(
                'border-t border-[var(--border-subtle)] px-5 py-8 text-center text-sm text-[var(--text-muted)]',
                className,
            )}
            {...props}
        />
    );
}
