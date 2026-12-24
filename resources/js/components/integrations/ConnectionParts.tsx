import { Check, CheckCircle2, Copy, Loader2, MoreHorizontal, Pencil, Trash2, XCircle } from 'lucide-react';
import { type ComponentType, type HTMLAttributes, type ReactNode, useEffect, useState } from 'react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';

type T = ReturnType<typeof useTranslation>['t'];

const STATES = [
    'healthy',
    'auth_failed',
    'unreachable',
    'ok',
    'success',
    'completed',
    'partial',
    'warning',
    'running',
    'pending',
    'failed',
    'error',
] as const;

/** Server states arrive as raw words; anything unknown is shown as sent rather than hidden. */
export function stateLabel(t: T, raw: string): string {
    const known = STATES.find((state) => state === raw.toLowerCase());
    return known ? t(`integrations.connections.states.${known}`) : raw;
}

/** Keeps the state and the buttons of every row in the same place, whatever each row offers. */
export function ConnectionControls({
    name,
    active,
    busy = false,
    menu = [],
    onEdit,
    onDelete,
    children,
}: {
    name: string;
    active: boolean;
    busy?: boolean;
    /** Secondary actions. When there are any, Edit joins them in the menu. */
    menu?: ConnectionMenuItem[];
    onEdit: () => void;
    onDelete: () => void;
    /** The one action worth a visible button. */
    children?: ReactNode;
}) {
    const { t } = useTranslation();
    return (
        <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
            <span className="inline-flex items-center gap-1.5 text-xs text-[var(--text-secondary)] lg:w-20">
                <span
                    className={cn(
                        'size-1.5 shrink-0 rounded-full',
                        active ? 'bg-[var(--success-fg)]' : 'bg-[var(--border-strong)]',
                    )}
                />
                {active ? t('common.enabled') : t('common.disabled')}
            </span>
            <div className="flex flex-wrap items-center gap-1 lg:min-w-60 lg:justify-end">
                {children}
                {menu.length > 0 ? (
                    <ConnectionMenu
                        name={name}
                        busy={busy}
                        items={[
                            ...menu,
                            { key: 'edit', label: t('common.edit'), icon: Pencil, disabled: false, onSelect: onEdit },
                        ]}
                    />
                ) : (
                    <EditButton name={name} onClick={onEdit} />
                )}
                <DeleteButton name={name} onClick={onDelete} />
            </div>
        </div>
    );
}

export type ConnectionMenuItem = {
    key: string;
    label: string;
    icon: ComponentType<{ className?: string }>;
    disabled?: boolean;
    testId?: string;
} & ({ onSelect: () => void; href?: undefined } | { href: string; onSelect?: undefined });

function ConnectionMenu({ name, busy, items }: { name: string; busy: boolean; items: ConnectionMenuItem[] }) {
    const { t } = useTranslation();
    return (
        <DropdownMenu>
            <DropdownMenuTrigger asChild>
                <Button
                    type="button"
                    size="icon"
                    variant="ghost"
                    className="max-sm:size-11"
                    title={t('common.moreOptions')}
                    aria-label={`${t('common.moreOptions')}: ${name}`}
                    aria-busy={busy}
                >
                    {busy ? <Loader2 className="size-4 animate-spin" /> : <MoreHorizontal className="size-4" />}
                </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end">
                {items.map(({ key, label, icon: Icon, disabled, testId, href, onSelect }) =>
                    href ? (
                        <DropdownMenuItem key={key} asChild className="max-sm:min-h-11">
                            <a href={href} data-testid={testId}>
                                <Icon className="size-4 text-[var(--text-muted)]" />
                                {label}
                            </a>
                        </DropdownMenuItem>
                    ) : (
                        <DropdownMenuItem
                            key={key}
                            className="max-sm:min-h-11"
                            disabled={disabled ?? busy}
                            data-testid={testId}
                            // The menu closes and returns focus first, so a dialog opened here gives it back on close.
                            onSelect={() => window.setTimeout(() => onSelect?.())}
                        >
                            <Icon className="size-4 text-[var(--text-muted)]" />
                            {label}
                        </DropdownMenuItem>
                    ),
                )}
            </DropdownMenuContent>
        </DropdownMenu>
    );
}

export function EditButton({ name, onClick }: { name: string; onClick: () => void }) {
    const { t } = useTranslation();
    return (
        <Button
            type="button"
            size="icon"
            variant="ghost"
            className="max-sm:size-11"
            title={t('common.edit')}
            aria-label={`${t('common.edit')}: ${name}`}
            onClick={onClick}
        >
            <Pencil className="size-4" />
        </Button>
    );
}

export function DeleteButton({ name, disabled, onClick }: { name: string; disabled?: boolean; onClick: () => void }) {
    const { t } = useTranslation();
    return (
        <Button
            type="button"
            size="icon"
            variant="ghost"
            disabled={disabled}
            className="text-[var(--text-muted)] hover:text-[var(--danger-fg)] max-sm:size-11"
            title={t('common.delete')}
            aria-label={`${t('common.delete')}: ${name}`}
            onClick={onClick}
        >
            <Trash2 className="size-4" />
        </Button>
    );
}

/** Lines under a row, aligned with its name. */
export function ConnectionDetails({ className, ...props }: HTMLAttributes<HTMLDivElement>) {
    return <div className={cn('mt-2 space-y-1 text-xs text-[var(--text-muted)] sm:pl-12', className)} {...props} />;
}

/** An address to paste elsewhere. It is always readable in full: copying needs HTTPS, selecting does not. */
export function AddressLine({ label, value, name }: { label: string; value: string; name?: string }) {
    const { t } = useTranslation();
    const [copied, setCopied] = useState(false);

    useEffect(() => {
        if (!copied) return;
        const timer = setTimeout(() => setCopied(false), 1500);
        return () => clearTimeout(timer);
    }, [copied]);

    const copy = async () => {
        try {
            await navigator.clipboard.writeText(value);
            setCopied(true);
        } catch {
            toast.error(t('common.copyFailed'));
        }
    };

    return (
        <div className="flex min-w-0 flex-wrap items-center gap-x-2">
            <span className="shrink-0">{label}</span>
            <span className="flex min-w-0 items-center gap-1">
                <code className="min-w-0 font-mono text-[11px] break-all text-[var(--text-secondary)] select-all">
                    {value}
                </code>
                <Button
                    type="button"
                    size="icon"
                    variant="ghost"
                    className="size-6 shrink-0 max-sm:size-11"
                    title={copied ? t('common.copied') : t('common.copy')}
                    aria-label={`${t('common.copy')} ${label}${name ? `: ${name}` : ''}`}
                    onClick={() => void copy()}
                >
                    {copied ? <Check className="size-3 text-[var(--success-fg)]" /> : <Copy className="size-3" />}
                </Button>
            </span>
        </div>
    );
}

/** Result of the last test, shown under the row it belongs to. */
export function ConnectionReport({
    ok,
    message,
    facts,
    children,
    ...props
}: HTMLAttributes<HTMLDivElement> & { ok: boolean; message: ReactNode; facts?: ReactNode }) {
    const Icon = ok ? CheckCircle2 : XCircle;
    return (
        <div role="status" className="space-y-2 pt-1 text-xs text-[var(--text-muted)]" {...props}>
            <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
                <span className="flex min-w-0 items-center gap-1.5 font-medium text-[var(--text-primary)]">
                    <Icon
                        className={cn('size-4 shrink-0', ok ? 'text-[var(--success-fg)]' : 'text-[var(--danger-fg)]')}
                    />
                    <span className="min-w-0 wrap-anywhere">{message}</span>
                </span>
                {facts && <span className="tabular-nums">{facts}</span>}
            </div>
            {children}
        </div>
    );
}

/** Switches at the end of a dialog form, separated by hairlines instead of boxes. */
export function FormSwitches({ className, ...props }: HTMLAttributes<HTMLDivElement>) {
    return (
        <div
            className={cn(
                'divide-y divide-[var(--border-subtle)] border-y border-[var(--border-subtle)] text-[var(--text-primary)]',
                className,
            )}
            {...props}
        />
    );
}

export function FormSwitch({
    label,
    hint,
    checked,
    onCheckedChange,
}: {
    label: ReactNode;
    hint?: ReactNode;
    checked: boolean;
    onCheckedChange: (checked: boolean) => void;
}) {
    return (
        <label className="flex cursor-pointer items-center justify-between gap-4 py-2.5 text-sm">
            <span className="min-w-0">
                <span className="block">{label}</span>
                {hint && <span className="block text-xs text-[var(--text-muted)]">{hint}</span>}
            </span>
            <Switch checked={checked} onCheckedChange={onCheckedChange} className="shrink-0" />
        </label>
    );
}

export function FormActions({
    onCancel,
    cancelLabel,
    children,
}: {
    onCancel: () => void;
    cancelLabel?: string;
    children: ReactNode;
}) {
    const { t } = useTranslation();
    return (
        <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
            <Button type="button" variant="outline" onClick={onCancel}>
                {cancelLabel ?? t('common.cancel')}
            </Button>
            {children}
        </div>
    );
}
