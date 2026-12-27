import { evaluateNumberExpression } from '@open-pencil/vue/controls/number-expression';
import { MIXED, type MixedValue } from '@open-pencil/vue/controls/node-props';
import type { LucideIcon } from 'lucide-react';
import { type ReactNode, use, useRef, useState } from 'react';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';
import { InterfaceContext } from './engine';
import { VariablePicker } from './VariablePicker';

const FIELD =
    'flex h-7 min-w-0 items-center rounded-md border border-[var(--border-default)] bg-[var(--bg-canvas)] text-xs text-[var(--text-primary)] focus-within:ring-2 focus-within:ring-[var(--accent-primary)]';

export function Section({ title, actions, children }: { title: string; actions?: ReactNode; children?: ReactNode }) {
    return (
        <section className="space-y-2 border-b border-[var(--border-default)] px-3 py-2.5" aria-label={title}>
            <div className="flex min-h-7 items-center gap-1">
                <h3 className="min-w-0 flex-1 truncate text-xs font-semibold text-[var(--text-primary)]">{title}</h3>
                {actions}
            </div>
            {children}
        </section>
    );
}

export function IconButton({
    icon: Icon,
    label,
    shortcut,
    active,
    className,
    ...props
}: {
    icon: LucideIcon;
    label: string;
    shortcut?: string;
    active?: boolean;
} & React.ComponentProps<'button'>) {
    return (
        <Tooltip>
            <TooltipTrigger asChild>
                <button
                    type="button"
                    aria-label={label}
                    aria-pressed={active}
                    className={cn(
                        'inline-flex h-7 w-7 shrink-0 items-center justify-center rounded-md text-[var(--text-secondary)] outline-none hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] focus-visible:ring-2 focus-visible:ring-[var(--accent-primary)] disabled:pointer-events-none disabled:opacity-40',
                        active && 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]',
                        className,
                    )}
                    {...props}
                >
                    <Icon className="h-3.5 w-3.5" />
                </button>
            </TooltipTrigger>
            <TooltipContent>{shortcut ? `${label} (${shortcut})` : label}</TooltipContent>
        </Tooltip>
    );
}

const round = (value: number) => Math.round(value * 100) / 100;

/**
 * A number that is typed (sums such as `100/3` work), stepped with the arrow keys, or dragged by its
 * label. `onPreview` follows a change as it goes, `onCommit` ends it as one step to undo.
 */
export function NumberField({
    label,
    mark,
    value,
    unit,
    min = -Infinity,
    max = Infinity,
    step = 1,
    disabled,
    className,
    follows,
    onPreview,
    onCommit,
    onCancel,
}: {
    label: string;
    /** What stands for the label in the field: a letter or an icon. */
    mark: ReactNode;
    value: MixedValue<number>;
    unit?: string;
    min?: number;
    max?: number;
    step?: number;
    disabled?: boolean;
    className?: string;
    /** The fields of the selected layers this is, when they can follow a variable. */
    follows?: readonly string[];
    onPreview: (value: number) => void;
    onCommit?: (value: number, previous: number) => void;
    onCancel?: () => void;
}) {
    const { t } = useTranslation();
    const [draft, setDraft] = useState<string | null>(null);
    const drag = useRef<{ x: number; from: number; now: number } | null>(null);
    const session = use(InterfaceContext);
    // What a variable sets is changed at the variable.
    const isFollowing =
        !!follows &&
        !!session &&
        [...session.state.selectedIds].some((id) => follows.some((path) => session.editor.getBoundVariable(id, path)));
    const isFixed = disabled || isFollowing;
    const mixed = value === MIXED;
    const current = mixed ? 0 : (value as number);
    const clamp = (next: number) => Math.min(max, Math.max(min, next));
    const set = (next: number) => {
        const kept = clamp(next);
        if (!mixed && kept === current) return;
        onPreview(kept);
        onCommit?.(kept, current);
    };
    const keepDraft = () => {
        if (draft === null) return;
        const typed = draft.replace(',', '.').replace(/[^\d.+\-*/()%\s]/g, '');
        const read = evaluateNumberExpression(typed, { current, mixed, max: Number.isFinite(max) ? max : undefined });
        setDraft(null);
        if (read.ok) set(read.value);
    };
    const field = (
        <label className={cn(FIELD, isFixed && 'opacity-60', follows ? 'flex-1' : className)} title={label}>
            <span
                className="flex h-full min-w-6 shrink-0 cursor-ew-resize touch-none items-center justify-center pl-1 text-[var(--text-muted)] select-none"
                onPointerDown={(event) => {
                    if (isFixed || event.button !== 0) return;
                    event.preventDefault();
                    event.currentTarget.setPointerCapture(event.pointerId);
                    drag.current = { x: event.clientX, from: current, now: current };
                }}
                onPointerMove={(event) => {
                    const state = drag.current;
                    if (!state) return;
                    const rate = event.shiftKey ? 10 : 1;
                    const next = clamp(round(state.from + Math.round((event.clientX - state.x) / 2) * step * rate));
                    if (next === state.now) return;
                    state.now = next;
                    onPreview(next);
                }}
                onPointerUp={() => {
                    const state = drag.current;
                    drag.current = null;
                    if (state && state.now !== state.from) onCommit?.(state.now, state.from);
                }}
                onPointerCancel={() => {
                    drag.current = null;
                    onCancel?.();
                }}
            >
                {mark}
            </span>
            <input
                className="h-full w-full min-w-0 bg-transparent px-1 tabular-nums outline-none"
                aria-label={label}
                disabled={isFixed}
                inputMode="decimal"
                placeholder={mixed ? t('interface.mixed') : undefined}
                value={draft ?? (mixed ? '' : `${round(current)}`)}
                onFocus={(event) => event.target.select()}
                onChange={(event) => setDraft(event.target.value)}
                onBlur={keepDraft}
                onKeyDown={(event) => {
                    event.stopPropagation();
                    if (event.key === 'Enter') event.currentTarget.blur();
                    else if (event.key === 'Escape') {
                        setDraft(null);
                        event.currentTarget.blur();
                    } else if (event.key === 'ArrowUp' || event.key === 'ArrowDown') {
                        event.preventDefault();
                        setDraft(null);
                        set(round(current + step * (event.shiftKey ? 10 : 1) * (event.key === 'ArrowUp' ? 1 : -1)));
                    }
                }}
            />
            {unit && <span className="pr-1.5 text-[var(--text-muted)]">{unit}</span>}
        </label>
    );
    if (!follows) return field;
    return (
        <span className={cn('flex min-w-0 items-center', className)}>
            {field}
            <VariablePicker type="FLOAT" paths={follows} />
        </span>
    );
}

export function TextField({
    label,
    value,
    placeholder,
    className,
    onCommit,
}: {
    label: string;
    value: string;
    placeholder?: string;
    className?: string;
    onCommit: (value: string) => void;
}) {
    const [draft, setDraft] = useState<string | null>(null);
    return (
        <input
            className={cn(FIELD, 'w-full px-2 outline-none focus-visible:ring-2', className)}
            aria-label={label}
            placeholder={placeholder}
            value={draft ?? value}
            onChange={(event) => setDraft(event.target.value)}
            onBlur={() => {
                if (draft !== null && draft !== value) onCommit(draft);
                setDraft(null);
            }}
            onKeyDown={(event) => {
                event.stopPropagation();
                if (event.key === 'Enter') event.currentTarget.blur();
                if (event.key === 'Escape') setDraft(null);
            }}
        />
    );
}

export function Choose<T extends string>({
    label,
    value,
    options,
    className,
    onChange,
}: {
    label: string;
    value: MixedValue<T> | null;
    options: readonly (readonly [T, string])[];
    className?: string;
    onChange: (value: T) => void;
}) {
    const { t } = useTranslation();
    return (
        <Select value={typeof value === 'string' ? value : ''} onValueChange={(next) => next && onChange(next as T)}>
            <SelectTrigger aria-label={label} title={label} className={cn('h-7 min-w-0 px-2 text-xs', className)}>
                <SelectValue placeholder={value === MIXED ? t('interface.mixed') : '—'} />
            </SelectTrigger>
            <SelectContent>
                {options.map(([key, text]) => (
                    <SelectItem key={key} value={key} className="text-xs">
                        {text}
                    </SelectItem>
                ))}
            </SelectContent>
        </Select>
    );
}

/** A few choices side by side, shown as icons. */
export function IconChoice<T extends string>({
    label,
    value,
    options,
    onChange,
}: {
    label: string;
    value: MixedValue<T> | null;
    options: readonly (readonly [T, LucideIcon, string])[];
    onChange: (value: T) => void;
}) {
    return (
        <div role="group" aria-label={label} className="flex rounded-md bg-[var(--bg-subtle)] p-0.5">
            {options.map(([key, icon, text]) => (
                <IconButton
                    key={key}
                    icon={icon}
                    label={text}
                    active={value === key}
                    className="h-6 flex-1"
                    onClick={() => onChange(key)}
                />
            ))}
        </div>
    );
}
