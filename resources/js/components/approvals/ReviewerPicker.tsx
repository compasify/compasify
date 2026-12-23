import { UserPlus } from 'lucide-react';
import { useEffect, useState } from 'react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { Command, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList } from '@/components/ui/command';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { useTranslation } from '@/i18n';
import { apiRequest } from '@/lib/http';
import type { ReviewerOption } from '@/types/approvals';

/** Picks someone from the people the server would accept as a reviewer. */
export function ReviewerPicker({
    searchUrl,
    excludeIds,
    onSelect,
    label,
    accessibleLabel,
    disabled = false,
    testId,
}: {
    /** Lists eligible reviewers; the typed text and `excludeIds` are added to it. */
    searchUrl: string;
    excludeIds: number[];
    onSelect: (user: ReviewerOption) => void;
    label: string;
    /** Says more than `label`, for example which step the picker belongs to. */
    accessibleLabel?: string;
    disabled?: boolean;
    testId?: string;
}) {
    const { t } = useTranslation();
    const [open, setOpen] = useState(false);
    const [query, setQuery] = useState('');
    const [results, setResults] = useState<ReviewerOption[]>([]);
    const exclude = excludeIds.join(',');

    useEffect(() => {
        if (!open) return;
        let stale = false;
        const timer = setTimeout(async () => {
            const separator = searchUrl.includes('?') ? '&' : '?';
            const res = await apiRequest<{ users: ReviewerOption[] }>(
                `${searchUrl}${separator}q=${encodeURIComponent(query)}&exclude=${exclude}`,
                { fallbackError: t('errors.serverErrorTitle') },
            );
            if (stale) return;
            if (res.ok) setResults(res.data?.users ?? []);
            else toast.error(res.error ?? t('errors.serverErrorTitle'));
        }, 150);
        return () => {
            stale = true;
            clearTimeout(timer);
        };
    }, [open, query, exclude, searchUrl, t]);

    return (
        <Popover open={open} onOpenChange={setOpen}>
            <PopoverTrigger asChild>
                <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    disabled={disabled}
                    aria-label={accessibleLabel}
                    data-testid={testId}
                >
                    <UserPlus className="h-3.5 w-3.5" />
                    {label}
                </Button>
            </PopoverTrigger>
            <PopoverContent align="start" className="w-64 p-0">
                <Command shouldFilter={false}>
                    <CommandInput
                        value={query}
                        onValueChange={setQuery}
                        placeholder={t('approvalReview.searchPeople')}
                    />
                    <CommandList>
                        <CommandEmpty>{t('common.noResults')}</CommandEmpty>
                        <CommandGroup>
                            {results
                                .filter((user) => !excludeIds.includes(user.id))
                                .map((user) => (
                                    <CommandItem
                                        key={user.id}
                                        value={String(user.id)}
                                        onSelect={() => {
                                            onSelect(user);
                                            setOpen(false);
                                        }}
                                    >
                                        <span className="min-w-0 flex-1">
                                            <span className="block truncate">{user.name}</span>
                                            <span className="block truncate text-[11px] text-[var(--text-muted)]">
                                                {user.email}
                                            </span>
                                        </span>
                                    </CommandItem>
                                ))}
                        </CommandGroup>
                    </CommandList>
                </Command>
            </PopoverContent>
        </Popover>
    );
}
