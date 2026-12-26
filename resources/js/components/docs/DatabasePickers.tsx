import { Check, ChevronDown, Search } from 'lucide-react';
import { type ReactNode, useEffect, useState } from 'react';
import { IssueTypeIcon } from '@/components/icons/JiraIcons';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Input } from '@/components/ui/input';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { findIssues } from '@/components/whiteboard/IssuePickerDialog';
import { useTranslation } from '@/i18n';
import { docsRequest } from '@/lib/docsApi';

interface PickerItem {
    value: string | number;
    name: string;
    content: ReactNode;
}

export function PersonLabel({ name, avatarUrl }: { name: string; avatarUrl?: string | null }) {
    return (
        <span className="inline-flex min-w-0 items-center gap-1.5 text-xs text-[var(--text-primary)]">
            <Avatar className="h-5 w-5">
                {avatarUrl && <AvatarImage src={avatarUrl} alt="" />}
                <AvatarFallback className="text-[10px]">{name.slice(0, 1).toUpperCase()}</AvatarFallback>
            </Avatar>
            <span className="truncate">{name}</span>
        </span>
    );
}

async function findPeople(query: string): Promise<PickerItem[] | null> {
    const res = await docsRequest<{ users: { id: number; name: string; avatar_url: string | null }[] }>(
        'GET',
        `/mentions/search?q=${encodeURIComponent(query)}`,
    );
    if (!res.ok || !res.data) return null;
    return res.data.users.map((user) => ({
        value: user.id,
        name: user.name,
        content: <PersonLabel name={user.name} avatarUrl={user.avatar_url} />,
    }));
}

async function findIssueItems(query: string): Promise<PickerItem[] | null> {
    const issues = await findIssues(query);
    return (
        issues?.map((issue) => ({
            value: issue.key,
            name: issue.key,
            content: (
                <>
                    <IssueTypeIcon
                        slug={issue.issue_type.slug}
                        icon={issue.issue_type.icon}
                        color={issue.issue_type.color}
                        size={14}
                    />
                    <span className="shrink-0 font-mono text-[11px] text-[var(--text-muted)]">{issue.key}</span>
                    <span className="truncate">{issue.summary}</span>
                </>
            ),
        })) ?? null
    );
}

/** A cell that opens a search box and takes one of the results. */
function SearchPicker({
    label,
    value,
    placeholder,
    search,
    onPick,
    className,
    children,
}: {
    label: string;
    value: string | number | null;
    placeholder: string;
    search: (query: string) => Promise<PickerItem[] | null>;
    onPick: (value: string | number | null, name: string | null) => void;
    className: string;
    children: ReactNode;
}) {
    const { t } = useTranslation();
    const [open, setOpen] = useState(false);
    const [query, setQuery] = useState('');
    const [found, setFound] = useState<PickerItem[] | null>(null);
    const [failed, setFailed] = useState(false);

    useEffect(() => {
        if (!open) return;
        let active = true;
        const timer = window.setTimeout(
            () => {
                void search(query.trim()).then((items) => {
                    if (!active) return;
                    setFailed(items === null);
                    setFound(items ?? []);
                });
            },
            query ? 200 : 0,
        );
        return () => {
            active = false;
            window.clearTimeout(timer);
        };
    }, [open, query, search]);

    const pick = (item: PickerItem | null) => {
        setOpen(false);
        setQuery('');
        const next = item?.value ?? null;
        if (next !== value) onPick(next, item?.name ?? null);
    };

    return (
        <Popover open={open} onOpenChange={setOpen}>
            <PopoverTrigger asChild>
                <button type="button" aria-label={label} className={className}>
                    {children}
                </button>
            </PopoverTrigger>
            <PopoverContent align="start" className="w-72 p-2">
                <div className="relative">
                    <Search className="absolute top-1/2 left-2.5 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-muted)]" />
                    <Input
                        autoFocus
                        value={query}
                        onChange={(e) => setQuery(e.target.value)}
                        placeholder={placeholder}
                        aria-label={placeholder}
                        className="h-8 pl-8 text-xs"
                    />
                </div>
                <ul className="mt-1.5 max-h-60 overflow-y-auto">
                    {value !== null && (
                        <li>
                            <button
                                type="button"
                                onClick={() => pick(null)}
                                className="w-full cursor-pointer rounded px-2 py-1.5 text-left text-xs text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                            >
                                {t('docs.database.clearCell')}
                            </button>
                        </li>
                    )}
                    {found?.length === 0 && (
                        <li className="px-2 py-3 text-center text-xs text-[var(--text-muted)]">
                            {t(failed ? 'docs.errors.generic' : 'common.noResults')}
                        </li>
                    )}
                    {found?.map((item) => (
                        <li key={item.value}>
                            <button
                                type="button"
                                aria-pressed={item.value === value}
                                onClick={() => pick(item)}
                                className="flex w-full cursor-pointer items-center gap-2 rounded px-2 py-1.5 text-left text-xs hover:bg-[var(--bg-hover)]"
                            >
                                <span className="flex min-w-0 flex-1 items-center gap-1.5">{item.content}</span>
                                {item.value === value && (
                                    <Check className="h-3.5 w-3.5 shrink-0 text-[var(--accent-fg)]" />
                                )}
                            </button>
                        </li>
                    ))}
                </ul>
            </PopoverContent>
        </Popover>
    );
}

export function PersonPicker({
    label,
    value,
    onPick,
    children,
}: {
    label: string;
    value: number | null;
    onPick: (id: number | null, name: string | null) => void;
    children?: ReactNode;
}) {
    const { t } = useTranslation();
    return (
        <SearchPicker
            label={label}
            value={value}
            placeholder={t('docs.database.findPerson')}
            search={findPeople}
            onPick={(next, name) => onPick(next as number | null, name)}
            className="flex h-7 w-full min-w-0 cursor-pointer items-center rounded px-1.5 text-left hover:bg-[var(--bg-hover)]"
        >
            {children ?? <span className="text-[var(--text-muted)]">{t('docs.database.pickPerson')}</span>}
        </SearchPicker>
    );
}

export function IssuePicker({
    label,
    value,
    onPick,
}: {
    label: string;
    value: string | null;
    onPick: (key: string | null) => void;
}) {
    const { t } = useTranslation();
    return (
        <SearchPicker
            label={label}
            value={value}
            placeholder={t('docs.database.findIssue')}
            search={findIssueItems}
            onPick={(next) => onPick(next as string | null)}
            className={`flex h-7 cursor-pointer items-center rounded px-1.5 text-left text-xs text-[var(--text-muted)] hover:bg-[var(--bg-hover)] ${value ? 'shrink-0' : 'w-full'}`}
        >
            {value ? <ChevronDown className="h-3.5 w-3.5" /> : t('docs.database.pickIssue')}
        </SearchPicker>
    );
}
