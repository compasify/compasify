import { ListFilter, Search } from 'lucide-react';
import { useState } from 'react';
import { Input } from '@/components/ui/input';
import { Button } from '@/components/ui/button';
import { Popover, PopoverTrigger, PopoverContent } from '@/components/ui/popover';
import { Checkbox } from '@/components/ui/checkbox';
import { useTranslation } from '@/i18n';

function normalize(text: string) {
    return text.toLowerCase().normalize('NFD').replace(/\p{M}/gu, '').replaceAll('đ', 'd');
}

export function useProjectSearch() {
    const [query, setQuery] = useState('');
    const [selected, setSelected] = useState<string[]>([]);
    const terms = normalize(query).split(/\s+/).filter(Boolean);
    const matches = (...fields: (string | number | null | undefined)[]) => {
        if (!terms.length) return true;
        const text = normalize(fields.join(' '));
        return terms.every((term) => text.includes(term));
    };
    return {
        matches,
        includes: (key: string) => !selected.length || selected.includes(key),
        controls: { query, setQuery, selected, setSelected },
    };
}

export function ProjectSearch({
    query,
    setQuery,
    selected,
    setSelected,
    options,
    empty,
    testId,
    onClear,
    extraActive,
}: ReturnType<typeof useProjectSearch>['controls'] & {
    options?: Record<string, string>;
    empty?: boolean;
    testId?: string;
    onClear?: () => void;
    extraActive?: boolean;
}) {
    const { t } = useTranslation();
    return (
        <div className="mr-auto flex max-w-full flex-wrap items-center gap-1.5">
            <div className="relative w-48 max-w-full">
                <Search className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-[var(--text-muted)]" />
                <Input
                    type="search"
                    data-testid={testId}
                    value={query}
                    placeholder={t('common.search')}
                    aria-label={t('common.search')}
                    className="h-8 pl-7 text-[13px]"
                    onChange={(e) => setQuery(e.target.value)}
                />
            </div>
            {options && (
                <Popover>
                    <PopoverTrigger asChild>
                        <Button
                            variant="outline"
                            size="sm"
                            className={
                                selected.length
                                    ? 'h-8 border-current bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                    : 'h-8'
                            }
                        >
                            <ListFilter className="size-4" />
                            {t('agile.board.filter')}
                            {selected.length > 0 && ` (${selected.length})`}
                        </Button>
                    </PopoverTrigger>
                    <PopoverContent align="start" className="w-52 p-2">
                        <p className="px-2 py-1 text-xs font-semibold">{t('agile.board.filterStatus')}</p>
                        {Object.entries(options).map(([key, label]) => (
                            <label
                                key={key}
                                className="flex cursor-pointer items-center gap-2 rounded px-2 py-1.5 text-sm hover:bg-[var(--bg-hover)]"
                            >
                                <Checkbox
                                    aria-label={label}
                                    checked={selected.includes(key)}
                                    onCheckedChange={(checked) =>
                                        setSelected(
                                            checked ? [...selected, key] : selected.filter((value) => value !== key),
                                        )
                                    }
                                />
                                {label}
                            </label>
                        ))}
                    </PopoverContent>
                </Popover>
            )}
            {(selected.length > 0 || extraActive) && (
                <Button
                    variant="ghost"
                    size="sm"
                    onClick={() => {
                        setSelected([]);
                        setQuery('');
                        onClear?.();
                    }}
                >
                    {t('agile.board.clearFilters')}
                </Button>
            )}
            {empty && (
                <span role="status" className="text-xs text-[var(--text-muted)]">
                    {t('common.noResults')}
                </span>
            )}
        </div>
    );
}
