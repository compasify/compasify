import type { ReactNode } from 'react';
import { Checkbox } from '@/components/ui/checkbox';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { cn } from '@/lib/utils';

export function Tick({
    label,
    checked,
    onChange,
    className,
}: {
    label: ReactNode;
    checked: boolean;
    onChange: (checked: boolean) => void;
    className?: string;
}) {
    return (
        <label className={cn('flex cursor-pointer items-center gap-2', className)}>
            <Checkbox checked={checked} onCheckedChange={(next) => onChange(next === true)} />
            {label}
        </label>
    );
}

/** One value out of a short list; `label` is shown above it unless it is hidden. */
export function Choice<T extends string>({
    label,
    value,
    options,
    onChange,
    isLabelHidden = false,
    className,
}: {
    label: string;
    value: T;
    options: [T, string][];
    onChange: (value: T) => void;
    isLabelHidden?: boolean;
    className?: string;
}) {
    return (
        <div className={cn(!isLabelHidden && 'space-y-1', 'text-xs text-[var(--text-secondary)]', className)}>
            {!isLabelHidden && <span>{label}</span>}
            <Select value={value} onValueChange={(next) => onChange(next as T)}>
                <SelectTrigger aria-label={label}>
                    <SelectValue />
                </SelectTrigger>
                <SelectContent>
                    {options.map(([key, text]) => (
                        <SelectItem key={key} value={key}>
                            {text}
                        </SelectItem>
                    ))}
                </SelectContent>
            </Select>
        </div>
    );
}
