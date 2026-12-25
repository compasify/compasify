import { RotateCcw, SlidersHorizontal } from 'lucide-react';
import type { ReactNode } from 'react';
import { ToolbarToggle } from '@/components/boards/ToolbarToggle';
import { Button } from '@/components/ui/button';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';

interface ViewSettingsPanelProps {
    title?: string;
    buttonLabel?: string;
    onReset?: () => void;
    testId?: string;
    children: ReactNode;
    widthClass?: string;
}

export function ViewSettingsPanel({
    title,
    buttonLabel,
    onReset,
    testId = 'view-settings-btn',
    children,
    widthClass = 'w-72',
}: ViewSettingsPanelProps) {
    const { t } = useTranslation();

    return (
        <Popover>
            <PopoverTrigger asChild>
                <ToolbarToggle
                    icon={SlidersHorizontal}
                    label={buttonLabel ?? t('agile.board.viewSettings')}
                    data-testid={testId}
                />
            </PopoverTrigger>
            <PopoverContent align="end" className={`${widthClass} p-0`}>
                <div className="flex items-center justify-between border-b border-[var(--border-default)] px-3.5 py-2.5">
                    <div className="flex items-center gap-1.5 text-xs font-semibold text-[var(--text-primary)]">
                        <SlidersHorizontal className="h-3.5 w-3.5 text-[var(--text-muted)]" />
                        <span>{title ?? t('agile.board.viewSettings')}</span>
                    </div>
                    {onReset && (
                        <Button
                            type="button"
                            size="sm"
                            variant="ghost"
                            onClick={onReset}
                            className="h-6 shrink-0 gap-1 px-1.5 text-[11px] text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                        >
                            <RotateCcw className="h-3 w-3" />
                            <span>{t('projectUi.resetDisplay')}</span>
                        </Button>
                    )}
                </div>
                <div className="scrollbar-thin max-h-[min(70vh,calc(var(--radix-popover-content-available-height,100vh)-3.5rem))] space-y-3 overflow-y-auto p-3.5 text-xs">
                    {children}
                </div>
            </PopoverContent>
        </Popover>
    );
}

/** A titled block of the panel; blocks are separated by a line. */
export function SettingsGroup({ title, children }: { title: string; children: ReactNode }) {
    return (
        <section className="space-y-1.5 border-t border-[var(--border-subtle)] pt-3 first:border-t-0 first:pt-0">
            <h3 className="font-semibold text-[var(--text-secondary)]">{title}</h3>
            {children}
        </section>
    );
}

/** One setting on one line: its name on the left, its control on the right. */
export function SettingsRow({ label, children }: { label: string; children: ReactNode }) {
    return (
        <label className="flex min-h-7 items-center justify-between gap-3">
            <span className="min-w-0">{label}</span>
            {children}
        </label>
    );
}

export function SettingsSwitch({
    label,
    checked,
    disabled,
    onChange,
}: {
    label: string;
    checked: boolean;
    disabled?: boolean;
    onChange: (checked: boolean) => void;
}) {
    return (
        <SettingsRow label={label}>
            <Switch aria-label={label} checked={checked} disabled={disabled} onCheckedChange={onChange} />
        </SettingsRow>
    );
}

/** A set of choices that can be on together, such as the columns to show. */
export function SettingsChips<T extends string>({
    options,
    selected,
    onToggle,
}: {
    options: { key: T; label: string }[];
    selected: readonly T[];
    onToggle: (key: T, on: boolean) => void;
}) {
    return (
        <div className="flex flex-wrap gap-1.5">
            {options.map(({ key, label }) => {
                const on = selected.includes(key);
                return (
                    <button
                        key={key}
                        type="button"
                        aria-pressed={on}
                        onClick={() => onToggle(key, !on)}
                        className="cursor-pointer rounded-md border border-[var(--border-default)] px-2 py-1 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] aria-pressed:border-[var(--accent-primary)] aria-pressed:bg-[var(--accent-subtle)] aria-pressed:text-[var(--accent-fg)]"
                    >
                        {label}
                    </button>
                );
            })}
        </div>
    );
}
