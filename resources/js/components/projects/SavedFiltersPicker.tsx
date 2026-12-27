import { Link } from '@inertiajs/react';
import { Bookmark, ExternalLink, Plus, Star } from 'lucide-react';
import { useCallback, useEffect, useMemo, useState } from 'react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { buildJsonHeaders } from '@/lib/http';
import type { UserSummary } from '@/types/auth';
import type { GroupDto } from '@/types/org';
import type { FilterShareScope, SavedFilterDto } from '@/types/search';

interface SavedFiltersListResponse {
    filters: SavedFilterDto[];
    users: UserSummary[];
    groups: GroupDto[];
}

interface SavedFiltersPickerProps {
    currentCql?: string;
    onApplyCql?: (cql: string) => void;
}

export function SavedFiltersPicker({ currentCql, onApplyCql }: SavedFiltersPickerProps) {
    const { t } = useTranslation();
    const [open, setOpen] = useState(false);
    const [loading, setLoading] = useState(false);
    const [data, setData] = useState<SavedFiltersListResponse>({ filters: [], users: [], groups: [] });
    const [tab, setTab] = useState<'all' | 'favorites'>('all');
    const [search, setSearch] = useState('');
    const [creating, setCreating] = useState(false);
    const [name, setName] = useState('');
    const [shareScope, setShareScope] = useState<FilterShareScope>('private');
    const [shareTargetId, setShareTargetId] = useState('');
    const [saving, setSaving] = useState(false);
    const [error, setError] = useState('');

    const loadFilters = useCallback(async () => {
        setLoading(true);
        try {
            const response = await fetch('/filters/list', {
                headers: { Accept: 'application/json' },
            });
            if (response.ok) {
                const payload = (await response.json()) as SavedFiltersListResponse;
                setData(payload);
            }
        } finally {
            setLoading(false);
        }
    }, []);

    useEffect(() => {
        if (open) void loadFilters();
    }, [open, loadFilters]);

    const visibleFilters = useMemo(() => {
        const needle = search.trim().toLowerCase();
        return data.filters.filter((f) => {
            if (tab === 'favorites' && !f.is_favorite) return false;
            if (needle && !f.name.toLowerCase().includes(needle) && !f.cql.toLowerCase().includes(needle)) {
                return false;
            }
            return true;
        });
    }, [data.filters, tab, search]);

    const toggleFavorite = async (filter: SavedFilterDto) => {
        const method = filter.is_favorite ? 'DELETE' : 'POST';
        const response = await fetch(`/filters/${filter.id}/favorite`, {
            method,
            headers: buildJsonHeaders(),
        });
        if (response.ok) {
            setData((prev) => ({
                ...prev,
                filters: prev.filters
                    .map((item) => (item.id === filter.id ? { ...item, is_favorite: !item.is_favorite } : item))
                    .sort((a, b) => Number(b.is_favorite) - Number(a.is_favorite) || a.name.localeCompare(b.name)),
            }));
        }
    };

    const handleSaveQuickFilter = async () => {
        if (!name.trim() || !currentCql?.trim() || saving) return;
        setSaving(true);
        setError('');
        try {
            const payload = {
                name: name.trim(),
                cql: currentCql.trim(),
                share_scope: shareScope,
                share_target_id:
                    shareScope === 'private' || shareScope === 'organization' || !shareTargetId
                        ? null
                        : Number(shareTargetId),
            };
            const response = await fetch('/filters', {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify(payload),
            });
            if (!response.ok) {
                const errData = (await response.json().catch(() => ({}))) as {
                    message?: string;
                    errors?: Record<string, string[]>;
                };
                const firstErr = errData.errors ? Object.values(errData.errors).flat()[0] : undefined;
                setError(firstErr ?? errData.message ?? t('errors.serverErrorTitle'));
                return;
            }
            toast.success(t('search.filters.savedSuccess'));
            setName('');
            setShareScope('private');
            setShareTargetId('');
            setCreating(false);
            await loadFilters();
        } finally {
            setSaving(false);
        }
    };

    return (
        <Popover open={open} onOpenChange={setOpen}>
            <PopoverTrigger asChild>
                <Button
                    type="button"
                    size="sm"
                    variant="outline"
                    data-testid="saved-filters-picker-btn"
                    className="h-8 shrink-0 gap-1.5 whitespace-nowrap text-xs"
                >
                    <Bookmark className="h-3.5 w-3.5" />
                    <span>{t('agile.board.savedFilters')}</span>
                </Button>
            </PopoverTrigger>
            <PopoverContent align="start" className="w-80 p-0">
                <div className="flex items-center justify-between border-b border-[var(--border-default)] px-3 py-2">
                    <div className="flex items-center gap-1">
                        <button
                            type="button"
                            onClick={() => setTab('all')}
                            className={`rounded px-2 py-0.5 text-xs font-medium cursor-pointer ${
                                tab === 'all'
                                    ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                    : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                            }`}
                        >
                            {t('common.all')}
                        </button>
                        <button
                            type="button"
                            onClick={() => setTab('favorites')}
                            className={`inline-flex items-center gap-1 rounded px-2 py-0.5 text-xs font-medium cursor-pointer ${
                                tab === 'favorites'
                                    ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                    : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                            }`}
                        >
                            <Star className="h-3 w-3" />
                            <span>{t('search.filters.favorites')}</span>
                        </button>
                    </div>
                    {currentCql && (
                        <Button
                            type="button"
                            size="sm"
                            variant="ghost"
                            onClick={() => setCreating((v) => !v)}
                            className="h-6 gap-1 px-1.5 text-[11px]"
                        >
                            <Plus className="h-3 w-3" />
                            <span>{t('common.save')}</span>
                        </Button>
                    )}
                </div>

                {creating && currentCql && (
                    <div className="space-y-2 border-b border-[var(--border-default)] bg-[var(--bg-subtle)]/50 p-3 text-xs">
                        <Input
                            value={name}
                            onChange={(e) => setName(e.target.value)}
                            placeholder={t('search.filters.name')}
                            className="h-7 text-xs"
                        />
                        <div className="grid grid-cols-1 gap-1.5">
                            <Select
                                value={shareScope}
                                onValueChange={(v) => {
                                    setShareScope(v as FilterShareScope);
                                    setShareTargetId('');
                                }}
                            >
                                <SelectTrigger className="h-7 text-xs">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="private">{t('search.filters.sharePrivate')}</SelectItem>
                                    <SelectItem value="user">{t('search.filters.shareUser')}</SelectItem>
                                    <SelectItem value="group">{t('search.filters.shareGroup')}</SelectItem>
                                    <SelectItem value="organization">{t('search.filters.shareOrg')}</SelectItem>
                                </SelectContent>
                            </Select>
                            {shareScope === 'user' && (
                                <Select
                                    value={shareTargetId || '__none__'}
                                    onValueChange={(v) => setShareTargetId(v === '__none__' ? '' : v)}
                                >
                                    <SelectTrigger className="h-7 text-xs">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="__none__">{t('ui.selectUser')}</SelectItem>
                                        {data.users.map((u) => (
                                            <SelectItem key={u.id} value={String(u.id)}>
                                                {u.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            )}
                            {shareScope === 'group' && (
                                <Select
                                    value={shareTargetId || '__none__'}
                                    onValueChange={(v) => setShareTargetId(v === '__none__' ? '' : v)}
                                >
                                    <SelectTrigger className="h-7 text-xs">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="__none__">{t('ui.selectGroup')}</SelectItem>
                                        {data.groups.map((g) => (
                                            <SelectItem key={g.id} value={String(g.id)}>
                                                {g.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            )}
                        </div>
                        {error && <p className="text-[11px] text-[var(--danger-fg)]">{error}</p>}
                        <div className="flex justify-end gap-1.5">
                            <Button
                                type="button"
                                size="sm"
                                variant="ghost"
                                className="h-6 text-[11px]"
                                onClick={() => setCreating(false)}
                            >
                                {t('common.cancel')}
                            </Button>
                            <Button
                                type="button"
                                size="sm"
                                className="h-6 text-[11px]"
                                disabled={saving || !name.trim()}
                                onClick={() => void handleSaveQuickFilter()}
                            >
                                {t('common.save')}
                            </Button>
                        </div>
                    </div>
                )}

                <div className="p-2">
                    <Input
                        value={search}
                        onChange={(e) => setSearch(e.target.value)}
                        placeholder={t('common.search')}
                        className="mb-2 h-7 text-xs"
                    />
                    <div className="max-h-60 space-y-1 overflow-y-auto">
                        {loading ? (
                            <p className="px-2 py-3 text-center text-xs text-[var(--text-muted)]">
                                {t('common.loading')}
                            </p>
                        ) : visibleFilters.length === 0 ? (
                            <p className="px-2 py-3 text-center text-xs text-[var(--text-muted)]">
                                {t('common.noResults')}
                            </p>
                        ) : (
                            visibleFilters.map((f) => (
                                <div
                                    key={f.id}
                                    className="flex items-center gap-1.5 rounded px-2 py-1.5 text-xs hover:bg-[var(--bg-hover)]"
                                >
                                    <button
                                        type="button"
                                        onClick={() => void toggleFavorite(f)}
                                        className={`shrink-0 cursor-pointer ${
                                            f.is_favorite
                                                ? 'text-amber-400'
                                                : 'text-[var(--text-muted)] hover:text-amber-400'
                                        }`}
                                        aria-label={
                                            f.is_favorite
                                                ? t('search.filters.unfavorite')
                                                : t('search.filters.favorite')
                                        }
                                    >
                                        <Star className="h-3.5 w-3.5" fill={f.is_favorite ? 'currentColor' : 'none'} />
                                    </button>
                                    {onApplyCql ? (
                                        <button
                                            type="button"
                                            onClick={() => {
                                                onApplyCql(f.cql);
                                                setOpen(false);
                                            }}
                                            className="min-w-0 flex-1 truncate text-left font-medium text-[var(--text-primary)] cursor-pointer"
                                            title={f.cql}
                                        >
                                            {f.name}
                                        </button>
                                    ) : (
                                        <Link
                                            href={`/issues?filter=${f.id}`}
                                            onClick={() => setOpen(false)}
                                            className="min-w-0 flex-1 truncate font-medium text-[var(--text-primary)] hover:underline"
                                            title={f.cql}
                                        >
                                            {f.name}
                                        </Link>
                                    )}
                                    <Link
                                        href={`/issues?filter=${f.id}`}
                                        className="shrink-0 text-[var(--text-muted)] hover:text-[var(--accent-fg)]"
                                        title={t('search.filters.openInNavigator')}
                                    >
                                        <ExternalLink className="h-3 w-3" />
                                    </Link>
                                </div>
                            ))
                        )}
                    </div>
                </div>

                <div className="border-t border-[var(--border-default)] px-3 py-1.5 text-right">
                    <Link
                        href="/filters"
                        onClick={() => setOpen(false)}
                        className="text-[11px] font-medium text-[var(--accent-fg)] hover:underline"
                    >
                        {t('search.filters.manageAll')}
                    </Link>
                </div>
            </PopoverContent>
        </Popover>
    );
}
