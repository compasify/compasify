import { Check, Layers } from 'lucide-react';
import { useState } from 'react';
import { Button } from '@/components/ui/button';
import { Command, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList } from '@/components/ui/command';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';

type Option = { value: string; label: string };

function normalize(text: string) {
    return text.trim().toLowerCase().normalize('NFD').replace(/\p{M}/gu, '').replaceAll('đ', 'd');
}

export function TableGrouping({
    projectId,
    scope = 'list',
    options,
    value,
    onChange,
}: {
    projectId: number;
    scope?: 'list' | 'board';
    options: Option[];
    value: string;
    onChange: (value: string) => void;
}) {
    const { t } = useTranslation();
    const [open, setOpen] = useState(false);
    const [search, setSearch] = useState('');
    const storageKey = `compasify.${scope}.groups.${projectId}`;
    const [recent, setRecent] = useState<string[]>(() => {
        try {
            const saved: unknown = JSON.parse(localStorage.getItem(storageKey) ?? '[]');
            return Array.isArray(saved) ? saved.filter((key) => typeof key === 'string').slice(0, 3) : [];
        } catch {
            return [];
        }
    });
    const active = value === 'none' ? undefined : options.find((option) => option.value === value);
    const query = normalize(search);
    const matches = options.filter((option) => normalize(option.label).includes(query));
    const previous = recent.flatMap((key) => matches.filter((option) => option.value === key));
    const choose = (key: string) => {
        onChange(key);
        setOpen(false);
        if (key === 'none') return;
        const next = [key, ...recent.filter((item) => item !== key)].slice(0, 3);
        setRecent(next);
        try {
            localStorage.setItem(storageKey, JSON.stringify(next));
        } catch {
            /* Session-only history. */
        }
    };
    const item = (option: Option) => (
        <CommandItem
            key={option.value}
            data-testid={`${scope}-group-${option.value}`}
            value={option.value}
            onSelect={() => choose(option.value)}
            className={cn(
                'text-xs',
                value === option.value &&
                    'bg-[var(--accent-subtle)] text-[var(--accent-fg)] data-[selected=true]:bg-[var(--accent-subtle)] data-[selected=true]:text-[var(--accent-fg)]',
            )}
        >
            <span className="truncate">{option.label}</span>
            {value === option.value && <Check className="ml-auto size-4 shrink-0" />}
        </CommandItem>
    );
    return (
        <Popover
            open={open}
            onOpenChange={(next) => {
                setOpen(next);
                setSearch('');
            }}
        >
            <PopoverTrigger asChild>
                <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    data-testid={scope === 'board' ? 'board-group-btn' : 'table-groupby-select'}
                    className={cn(
                        'h-8 max-w-56 shrink-0 whitespace-nowrap text-xs',
                        active &&
                            'border-current bg-[var(--accent-subtle)] text-[var(--accent-fg)] hover:text-[var(--accent-fg)]',
                    )}
                >
                    <Layers className="size-4" />
                    <span className="truncate">
                        {t('views.table.group')}
                        {active && `: ${active.label}`}
                    </span>
                </Button>
            </PopoverTrigger>
            <PopoverContent align="start" className="w-72 max-w-[90vw] p-0">
                <Command label={t('views.table.groupBy')} shouldFilter={false}>
                    <CommandInput
                        value={search}
                        onValueChange={setSearch}
                        placeholder={t('views.table.searchGroups')}
                    />
                    <CommandList>
                        <CommandEmpty>{t('common.noResults')}</CommandEmpty>
                        {previous.length > 0 && (
                            <CommandGroup heading={t('views.table.recentGroups')}>{previous.map(item)}</CommandGroup>
                        )}
                        {matches.length > previous.length && (
                            <CommandGroup heading={t('views.table.groupBy')}>
                                {matches.filter((option) => !recent.includes(option.value)).map(item)}
                            </CommandGroup>
                        )}
                    </CommandList>
                </Command>
            </PopoverContent>
        </Popover>
    );
}
