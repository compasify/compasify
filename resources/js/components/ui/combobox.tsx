import { Check, ChevronsUpDown } from 'lucide-react';
import * as React from 'react';
import { Button } from '@/components/ui/button';
import { Command, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList } from '@/components/ui/command';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { useTranslation } from '@/i18n';
import { cn, stripDiacritics } from '@/lib/utils';

export interface ComboboxOption {
    value: string;
    label: string;
    icon?: React.ReactNode;
    keywords?: string;
}

export interface ComboboxProps {
    options: ComboboxOption[];
    value: string;
    onValueChange: (value: string) => void;
    placeholder?: string;
    searchPlaceholder?: string;
    emptyText?: string;
    className?: string;
    disabled?: boolean;
    'data-testid'?: string;
    'aria-label'?: string;
}

export function Combobox({
    options,
    value,
    onValueChange,
    placeholder,
    searchPlaceholder,
    emptyText,
    className,
    disabled = false,
    'data-testid': testId,
    'aria-label': ariaLabel,
}: ComboboxProps) {
    const { t } = useTranslation();
    const [open, setOpen] = React.useState(false);
    const selected = options.find((opt) => opt.value === value);

    return (
        <Popover open={open} onOpenChange={setOpen}>
            <PopoverTrigger asChild>
                <Button
                    type="button"
                    variant="outline"
                    role="combobox"
                    aria-expanded={open}
                    aria-label={ariaLabel}
                    data-testid={testId}
                    disabled={disabled}
                    className={cn(
                        'h-9 w-full justify-between px-3 font-normal text-[var(--text-primary)]',
                        !selected && 'text-[var(--text-muted)]',
                        className,
                    )}
                >
                    <span className="flex min-w-0 items-center gap-2">
                        {selected?.icon}
                        <span className="truncate">
                            {selected?.label ?? placeholder ?? t('common.selectPlaceholder')}
                        </span>
                    </span>
                    <ChevronsUpDown className="ml-2 h-4 w-4 shrink-0 text-[var(--text-muted)] opacity-70" />
                </Button>
            </PopoverTrigger>
            <PopoverContent align="start" className="w-[--radix-popover-trigger-width] min-w-[200px] p-0">
                <Command
                    filter={(text, search) =>
                        stripDiacritics(text).toLowerCase().includes(stripDiacritics(search).toLowerCase()) ? 1 : 0
                    }
                >
                    <CommandInput placeholder={searchPlaceholder ?? t('common.searchInput')} />
                    <CommandList>
                        <CommandEmpty>{emptyText ?? t('common.noResults')}</CommandEmpty>
                        <CommandGroup>
                            {options.map((opt) => (
                                <CommandItem
                                    key={opt.value}
                                    value={`${opt.label} ${opt.keywords ?? ''}`}
                                    onSelect={() => {
                                        onValueChange(opt.value);
                                        setOpen(false);
                                    }}
                                >
                                    <Check
                                        className={cn(
                                            'h-3.5 w-3.5 shrink-0 text-[var(--accent-fg)]',
                                            value === opt.value ? 'opacity-100' : 'opacity-0',
                                        )}
                                    />
                                    {opt.icon}
                                    <span className="truncate">{opt.label}</span>
                                </CommandItem>
                            ))}
                        </CommandGroup>
                    </CommandList>
                </Command>
            </PopoverContent>
        </Popover>
    );
}
