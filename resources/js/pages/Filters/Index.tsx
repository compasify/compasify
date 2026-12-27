import { Head, Link, router, usePage } from '@inertiajs/react';
import { Bell, ExternalLink, Pencil, Plus, Star, Trash2 } from 'lucide-react';
import { useMemo, useState } from 'react';
import { EmptyState } from '@/components/empty/EmptyState';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { AppShell } from '@/layouts/AppShell';
import { useTranslation } from '@/i18n';
import type { SharedPageProps, UserSummary } from '@/types/auth';
import type { FilterShareScope, SavedFilterDto, SavedFilterShareDto, SubscriptionFrequency } from '@/types/search';
import type { GroupDto, Organization, Project, TeamDto } from '@/types/org';

interface FiltersPageProps extends SharedPageProps {
    organization: Organization;
    filters: SavedFilterDto[];
    projects: Project[];
    groups: GroupDto[];
    teams: TeamDto[];
    users: UserSummary[];
}

export default function FiltersIndex() {
    const { t } = useTranslation();
    const {
        url,
        props: { auth, filters, projects, groups, teams, users },
    } = usePage<FiltersPageProps>();
    const initialQuery = new URLSearchParams(url.split('?')[1]);
    const currentUserId = auth.user?.id;

    const [tab, setTab] = useState<'mine' | 'favorites' | 'shared'>('mine');
    const [editingFilter, setEditingFilter] = useState<SavedFilterDto | null>(null);
    const [formOpen, setFormOpen] = useState(() => initialQuery.get('new') === '1');

    // Filter form state
    const [name, setName] = useState('');
    const [description, setDescription] = useState('');
    const [cql, setCql] = useState(() => initialQuery.get('cql') || 'ORDER BY updated DESC');
    const [shareScope, setShareScope] = useState<FilterShareScope>('private');
    const [shareTargetId, setShareTargetId] = useState<string>('');
    const [shares, setShares] = useState<SavedFilterShareDto[]>([]);
    const [newShareType, setNewShareType] = useState<FilterShareScope>('user');
    const [newShareTargetId, setNewShareTargetId] = useState<string>('');
    const [newSharePermission, setNewSharePermission] = useState<'view' | 'edit'>('view');
    const [formError, setFormError] = useState('');
    const [savingFilter, setSavingFilter] = useState(false);

    // Subscription modal state
    const [subFilter, setSubFilter] = useState<SavedFilterDto | null>(null);
    const [frequency, setFrequency] = useState<SubscriptionFrequency>('daily');
    const [cronExpr, setCronExpr] = useState('');
    const [recipientType, setRecipientType] = useState<'self' | 'group' | 'users'>('self');
    const [recipientIdsText, setRecipientIdsText] = useState('');
    const [emailWhenEmpty, setEmailWhenEmpty] = useState(false);

    const visibleFilters = useMemo(() => {
        if (tab === 'mine') return filters.filter((f) => f.owner_id === currentUserId);
        if (tab === 'favorites') return filters.filter((f) => f.is_favorite);
        return filters.filter((f) => f.share_scope !== 'private' || (f.shares?.length ?? 0) > 0);
    }, [filters, tab, currentUserId]);

    const openCreate = () => {
        setFormError('');
        setEditingFilter(null);
        setName('');
        setDescription('');
        setCql('ORDER BY updated DESC');
        setShareScope('private');
        setShareTargetId('');
        setShares([]);
        setNewShareType('user');
        setNewShareTargetId('');
        setNewSharePermission('view');
        setFormOpen(true);
    };

    const openEdit = (f: SavedFilterDto) => {
        setFormError('');
        setEditingFilter(f);
        setName(f.name);
        setDescription(f.description ?? '');
        setCql(f.cql);
        setShareScope(f.share_scope);
        setShareTargetId(f.share_target_id ? String(f.share_target_id) : '');
        setShares(f.shares ?? []);
        setNewShareType('user');
        setNewShareTargetId('');
        setNewSharePermission('view');
        setFormOpen(true);
    };

    const resolveShareTargetName = (type: FilterShareScope, targetId: number | null): string | null => {
        if (targetId === null) return null;
        if (type === 'user') return users.find((u) => u.id === targetId)?.name ?? `#${targetId}`;
        if (type === 'group') return groups.find((g) => g.id === targetId)?.name ?? `#${targetId}`;
        if (type === 'team') return teams.find((tm) => tm.id === targetId)?.name ?? `#${targetId}`;
        if (type === 'project') {
            const proj = projects.find((p) => p.id === targetId);
            return proj ? `${proj.key} — ${proj.name}` : `#${targetId}`;
        }
        return null;
    };

    const addShareRule = () => {
        const needsTarget = newShareType !== 'organization';
        const targetNum = needsTarget ? Number(newShareTargetId) : null;
        if (needsTarget && (!targetNum || !Number.isFinite(targetNum))) return;
        setShares((prev) => {
            const exists = prev.some((s) => s.share_type === newShareType && s.target_id === targetNum);
            if (exists) {
                return prev.map((s) =>
                    s.share_type === newShareType && s.target_id === targetNum
                        ? { ...s, permission: newSharePermission }
                        : s,
                );
            }
            return [
                ...prev,
                {
                    share_type: newShareType,
                    target_id: targetNum,
                    target_name: resolveShareTargetName(newShareType, targetNum),
                    permission: newSharePermission,
                },
            ];
        });
        setNewShareTargetId('');
    };

    const canManageEditingSharing = !editingFilter || (editingFilter.can_manage_sharing ?? editingFilter.can_edit);

    const saveFilter = () => {
        if (savingFilter || !name.trim() || !cql.trim()) return;
        const payload: Record<string, unknown> = {
            name: name.trim(),
            description: description.trim() || null,
            cql: cql.trim(),
        };
        if (canManageEditingSharing) {
            payload.share_scope = shareScope;
            payload.share_target_id =
                shareScope === 'private' ||
                shareScope === 'organization' ||
                !shareTargetId ||
                shareTargetId === '__none__'
                    ? null
                    : Number(shareTargetId);
            payload.shares = shares.map((s) => ({
                share_type: s.share_type,
                target_id: s.target_id,
                permission: s.permission,
            }));
        }
        setFormError('');
        setSavingFilter(true);
        router.visit(editingFilter ? `/filters/${editingFilter.id}` : '/filters', {
            method: editingFilter ? 'patch' : 'post',
            data: payload as never,
            preserveState: true,
            preserveScroll: true,
            onSuccess: () => setFormOpen(false),
            onError: (errors) => setFormError(Object.values(errors).flat()[0] ?? t('errors.serverErrorTitle')),
            onFinish: () => setSavingFilter(false),
        });
    };

    const toggleFavorite = (f: SavedFilterDto) => {
        if (f.is_favorite) router.delete(`/filters/${f.id}/favorite`, { preserveScroll: true });
        else router.post(`/filters/${f.id}/favorite`, {}, { preserveScroll: true });
    };

    const deleteFilter = (f: SavedFilterDto) => {
        router.delete(`/filters/${f.id}`, { preserveScroll: true });
    };

    const addSubscription = () => {
        if (!subFilter) return;
        const recipientIds = recipientIdsText
            .split(',')
            .map((s) => Number(s.trim()))
            .filter((n) => Number.isFinite(n) && n > 0);
        router.post(
            `/filters/${subFilter.id}/subscriptions`,
            {
                frequency,
                cron_expr: frequency === 'cron' ? cronExpr.trim() || null : null,
                recipient_type: recipientType,
                recipient_ids: recipientIds,
                email_when_empty: emailWhenEmpty,
                is_active: true,
            },
            {
                preserveScroll: true,
                onSuccess: () => {
                    setCronExpr('');
                    setRecipientIdsText('');
                },
            },
        );
    };

    const activeSubFilter = useMemo(
        () => (subFilter ? (filters.find((f) => f.id === subFilter.id) ?? subFilter) : null),
        [filters, subFilter],
    );

    return (
        <AppShell>
            <Head title={t('search.filters.title')} />

            <div className="mx-auto max-w-6xl space-y-5 px-4 py-6 sm:px-6">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div>
                        <h1 className="text-xl font-semibold text-[var(--text-primary)]">
                            {t('search.filters.title')}
                        </h1>
                        <p className="text-xs text-[var(--text-muted)]">{t('search.filters.subtitle')}</p>
                    </div>
                    <Button size="sm" onClick={openCreate} className="gap-1.5 text-xs">
                        <Plus className="h-3.5 w-3.5" />
                        {t('search.filters.newFilter')}
                    </Button>
                </div>

                {/* Tabs */}
                <div className="flex gap-1 border-b border-[var(--border-subtle)]">
                    {(
                        [
                            ['mine', t('search.filters.tabMine')],
                            ['favorites', t('search.filters.tabFavorites')],
                            ['shared', t('search.filters.tabShared')],
                        ] as const
                    ).map(([key, label]) => (
                        <button
                            key={key}
                            type="button"
                            onClick={() => setTab(key)}
                            className={`border-b-2 px-3 py-2 text-xs font-medium transition-colors ${
                                tab === key
                                    ? 'border-[var(--accent-fg)] text-[var(--accent-fg)]'
                                    : 'border-transparent text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                            }`}
                        >
                            {label}
                        </button>
                    ))}
                </div>

                {/* Filter list */}
                {visibleFilters.length === 0 ? (
                    <EmptyState variant="filters" actionLabel={t('empty.filters.cta')} onAction={openCreate} />
                ) : (
                    <div className="divide-y divide-[var(--border-subtle)] rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] shadow-xs">
                        {visibleFilters.map((f) => (
                            <div key={f.id} className="flex flex-wrap items-center justify-between gap-3 px-4 py-3">
                                <div className="min-w-0 flex-1 space-y-1">
                                    <div className="flex items-center gap-2">
                                        <button
                                            type="button"
                                            onClick={() => toggleFavorite(f)}
                                            className={`transition-colors ${
                                                f.is_favorite
                                                    ? 'text-amber-400'
                                                    : 'text-[var(--text-muted)] hover:text-amber-400'
                                            }`}
                                            title={
                                                f.is_favorite
                                                    ? t('search.filters.unfavorite')
                                                    : t('search.filters.favorite')
                                            }
                                        >
                                            <Star className="h-4 w-4" fill={f.is_favorite ? 'currentColor' : 'none'} />
                                        </button>
                                        <Link
                                            href={`/issues?filter=${f.id}`}
                                            className="text-sm font-semibold text-[var(--text-primary)] hover:text-[var(--accent-fg)] hover:underline"
                                        >
                                            {f.name}
                                        </Link>
                                        <span className="rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 text-[11px] uppercase text-[var(--text-muted)]">
                                            {f.share_scope}
                                            {f.share_target_name ? `: ${f.share_target_name}` : ''}
                                        </span>
                                        {(f.shares ?? []).map((share, idx) => (
                                            <span
                                                key={`${share.share_type}-${share.target_id ?? 'all'}-${idx}`}
                                                className="rounded border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-1.5 py-0.5 text-[10px] text-[var(--text-secondary)]"
                                            >
                                                {share.share_type}
                                                {share.target_name ? `: ${share.target_name}` : ''} ({share.permission})
                                            </span>
                                        ))}
                                        {f.owner_name && (
                                            <span className="text-[11px] text-[var(--text-muted)]">
                                                {t('ui.filterByOwner', { name: f.owner_name })}
                                            </span>
                                        )}
                                    </div>
                                    {f.description && (
                                        <p className="text-xs text-[var(--text-secondary)]">{f.description}</p>
                                    )}
                                    <p className="truncate font-mono text-[11px] text-[var(--text-muted)]">{f.cql}</p>
                                </div>

                                <div className="flex items-center gap-1.5">
                                    <Link
                                        href={`/issues?filter=${f.id}`}
                                        className="inline-flex h-8 items-center gap-1 rounded-md border border-[var(--border-subtle)] px-2.5 text-xs font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
                                    >
                                        <ExternalLink className="h-3.5 w-3.5" />
                                        {t('search.filters.openInNavigator')}
                                    </Link>
                                    <Button
                                        size="sm"
                                        variant="outline"
                                        onClick={() => setSubFilter(f)}
                                        className="h-8 gap-1 text-xs"
                                    >
                                        <Bell className="h-3.5 w-3.5" />
                                        {(f.subscriptions?.length ?? 0) > 0 ? f.subscriptions?.length : ''}
                                    </Button>
                                    {f.can_edit && (
                                        <>
                                            <Button
                                                size="sm"
                                                variant="ghost"
                                                onClick={() => openEdit(f)}
                                                className="h-8 w-8 p-0"
                                            >
                                                <Pencil className="h-3.5 w-3.5" />
                                            </Button>
                                            {(f.can_manage_sharing ?? true) && (
                                                <Button
                                                    size="sm"
                                                    variant="ghost"
                                                    onClick={() => deleteFilter(f)}
                                                    className="h-8 w-8 p-0 text-rose-500"
                                                >
                                                    <Trash2 className="h-3.5 w-3.5" />
                                                </Button>
                                            )}
                                        </>
                                    )}
                                </div>
                            </div>
                        ))}
                    </div>
                )}
            </div>

            {/* Create/Edit Filter Dialog */}
            <Dialog open={formOpen} onOpenChange={setFormOpen}>
                <DialogContent>
                    <DialogHeader>
                        <DialogTitle>
                            {editingFilter ? t('search.filters.editFilter') : t('search.filters.newFilter')}
                        </DialogTitle>
                    </DialogHeader>
                    <div className="space-y-3 text-xs">
                        <div>
                            <label className="mb-1 block font-medium">{t('search.filters.name')}</label>
                            <Input value={name} onChange={(e) => setName(e.target.value)} />
                        </div>
                        <div>
                            <label className="mb-1 block font-medium">{t('search.filters.description')}</label>
                            <Input value={description} onChange={(e) => setDescription(e.target.value)} />
                        </div>
                        <div>
                            <label className="mb-1 block font-medium">{t('search.filters.cql')}</label>
                            <Input value={cql} onChange={(e) => setCql(e.target.value)} className="font-mono" />
                        </div>
                        {canManageEditingSharing && (
                            <>
                                <div>
                                    <label className="mb-1 block font-medium">{t('search.filters.sharing')}</label>
                                    <Select
                                        value={shareScope}
                                        onValueChange={(v) => {
                                            setShareScope(v as FilterShareScope);
                                            setShareTargetId('');
                                        }}
                                    >
                                        <SelectTrigger className="h-9 text-xs">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="private">{t('search.filters.sharePrivate')}</SelectItem>
                                            <SelectItem value="user">{t('search.filters.shareUser')}</SelectItem>
                                            <SelectItem value="project">{t('search.filters.shareProject')}</SelectItem>
                                            <SelectItem value="group">{t('search.filters.shareGroup')}</SelectItem>
                                            <SelectItem value="team">{t('search.filters.shareTeam')}</SelectItem>
                                            <SelectItem value="organization">{t('search.filters.shareOrg')}</SelectItem>
                                        </SelectContent>
                                    </Select>
                                </div>

                                {shareScope === 'user' && (
                                    <Select value={shareTargetId || '__none__'} onValueChange={setShareTargetId}>
                                        <SelectTrigger className="h-9 text-xs" aria-label={t('ui.selectUser')}>
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="__none__">{t('ui.selectUser')}</SelectItem>
                                            {users.map((user) => (
                                                <SelectItem key={user.id} value={String(user.id)}>
                                                    {user.name} — {user.email}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                )}
                                {shareScope === 'project' && (
                                    <Select value={shareTargetId || '__none__'} onValueChange={setShareTargetId}>
                                        <SelectTrigger className="h-9 text-xs">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="__none__">{t('ui.selectProject')}</SelectItem>
                                            {projects.map((p) => (
                                                <SelectItem key={p.id} value={String(p.id)}>
                                                    {p.key} — {p.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                )}
                                {shareScope === 'group' && (
                                    <Select value={shareTargetId || '__none__'} onValueChange={setShareTargetId}>
                                        <SelectTrigger className="h-9 text-xs">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="__none__">{t('ui.selectGroup')}</SelectItem>
                                            {groups.map((g) => (
                                                <SelectItem key={g.id} value={String(g.id)}>
                                                    {g.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                )}
                                {shareScope === 'team' && (
                                    <Select value={shareTargetId || '__none__'} onValueChange={setShareTargetId}>
                                        <SelectTrigger className="h-9 text-xs">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="__none__">{t('ui.selectTeam')}</SelectItem>
                                            {teams.map((tm) => (
                                                <SelectItem key={tm.id} value={String(tm.id)}>
                                                    {tm.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                )}

                                <div className="space-y-2 rounded-md border border-[var(--border-subtle)] p-2.5">
                                    <label className="block font-medium text-[var(--text-secondary)]">
                                        {t('search.filters.additionalShares')}
                                    </label>
                                    {shares.length > 0 && (
                                        <div className="flex flex-wrap gap-1.5">
                                            {shares.map((s, idx) => (
                                                <span
                                                    key={`${s.share_type}-${s.target_id ?? 'all'}-${idx}`}
                                                    className="inline-flex items-center gap-1 rounded-md border border-[var(--border-default)] bg-[var(--bg-subtle)] px-2 py-0.5 text-[11px]"
                                                >
                                                    <span>
                                                        {s.share_type}
                                                        {s.target_name ? `: ${s.target_name}` : ''} ({s.permission})
                                                    </span>
                                                    <button
                                                        type="button"
                                                        onClick={() =>
                                                            setShares((prev) => prev.filter((_, i) => i !== idx))
                                                        }
                                                        className="ml-0.5 text-[var(--text-muted)] hover:text-[var(--danger-fg)] cursor-pointer"
                                                        aria-label={t('common.delete')}
                                                    >
                                                        ×
                                                    </button>
                                                </span>
                                            ))}
                                        </div>
                                    )}
                                    <div className="grid grid-cols-1 gap-1.5 sm:grid-cols-3">
                                        <Select
                                            value={newShareType}
                                            onValueChange={(v) => {
                                                setNewShareType(v as FilterShareScope);
                                                setNewShareTargetId('');
                                            }}
                                        >
                                            <SelectTrigger className="h-8 text-xs">
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                <SelectItem value="user">{t('search.filters.shareUser')}</SelectItem>
                                                <SelectItem value="group">{t('search.filters.shareGroup')}</SelectItem>
                                                <SelectItem value="team">{t('search.filters.shareTeam')}</SelectItem>
                                                <SelectItem value="project">
                                                    {t('search.filters.shareProject')}
                                                </SelectItem>
                                                <SelectItem value="organization">
                                                    {t('search.filters.shareOrg')}
                                                </SelectItem>
                                            </SelectContent>
                                        </Select>

                                        {newShareType !== 'organization' ? (
                                            <Select
                                                value={newShareTargetId || '__none__'}
                                                onValueChange={(v) => setNewShareTargetId(v === '__none__' ? '' : v)}
                                            >
                                                <SelectTrigger className="h-8 text-xs">
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    <SelectItem value="__none__">{t('common.select')}</SelectItem>
                                                    {newShareType === 'user' &&
                                                        users.map((u) => (
                                                            <SelectItem key={u.id} value={String(u.id)}>
                                                                {u.name}
                                                            </SelectItem>
                                                        ))}
                                                    {newShareType === 'group' &&
                                                        groups.map((g) => (
                                                            <SelectItem key={g.id} value={String(g.id)}>
                                                                {g.name}
                                                            </SelectItem>
                                                        ))}
                                                    {newShareType === 'team' &&
                                                        teams.map((tm) => (
                                                            <SelectItem key={tm.id} value={String(tm.id)}>
                                                                {tm.name}
                                                            </SelectItem>
                                                        ))}
                                                    {newShareType === 'project' &&
                                                        projects.map((p) => (
                                                            <SelectItem key={p.id} value={String(p.id)}>
                                                                {p.key} — {p.name}
                                                            </SelectItem>
                                                        ))}
                                                </SelectContent>
                                            </Select>
                                        ) : (
                                            <div className="flex items-center text-[11px] text-[var(--text-muted)]">
                                                {t('search.filters.shareOrg')}
                                            </div>
                                        )}

                                        <div className="flex items-center gap-1">
                                            <Select
                                                value={newSharePermission}
                                                onValueChange={(v) => setNewSharePermission(v as 'view' | 'edit')}
                                            >
                                                <SelectTrigger className="h-8 text-xs">
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    <SelectItem value="view">
                                                        {t('search.filters.permissionView')}
                                                    </SelectItem>
                                                    <SelectItem value="edit">
                                                        {t('search.filters.permissionEdit')}
                                                    </SelectItem>
                                                </SelectContent>
                                            </Select>
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                className="h-8 px-2 text-xs"
                                                onClick={addShareRule}
                                            >
                                                <Plus className="h-3.5 w-3.5" />
                                            </Button>
                                        </div>
                                    </div>
                                </div>
                            </>
                        )}

                        {formError && (
                            <p role="alert" className="text-[var(--danger-fg)]">
                                {formError}
                            </p>
                        )}
                        <div className="flex justify-end gap-2 pt-2">
                            <Button variant="outline" size="sm" onClick={() => setFormOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button
                                size="sm"
                                onClick={saveFilter}
                                disabled={savingFilter || !name.trim() || !cql.trim()}
                            >
                                {t('common.save')}
                            </Button>
                        </div>
                    </div>
                </DialogContent>
            </Dialog>

            {/* Subscriptions Modal */}
            <Dialog open={Boolean(activeSubFilter)} onOpenChange={(open) => !open && setSubFilter(null)}>
                <DialogContent className="max-w-lg">
                    <DialogHeader>
                        <DialogTitle>
                            {t('search.filters.subscriptions')} — {activeSubFilter?.name}
                        </DialogTitle>
                    </DialogHeader>
                    {activeSubFilter && (
                        <div className="space-y-4 text-xs">
                            <div className="divide-y divide-[var(--border-subtle)] rounded-lg border border-[var(--border-subtle)]">
                                {(activeSubFilter.subscriptions ?? []).length === 0 ? (
                                    <p className="p-3 text-center text-[var(--text-muted)]">
                                        {t('search.filters.noSubscriptions')}
                                    </p>
                                ) : (
                                    activeSubFilter.subscriptions?.map((s) => (
                                        <div key={s.id} className="flex items-center justify-between gap-2 px-3 py-2">
                                            <div>
                                                <div className="font-medium capitalize">
                                                    {s.frequency} {s.cron_expr ? `(${s.cron_expr})` : ''}
                                                </div>
                                                <div className="text-[11px] text-[var(--text-muted)]">
                                                    {t('ui.subRecipientsNext', {
                                                        type: s.recipient_type,
                                                        next: s.next_run_at ? String(s.next_run_at).slice(0, 16) : '—',
                                                    })}
                                                </div>
                                            </div>
                                            <Button
                                                size="sm"
                                                variant="ghost"
                                                aria-label={t('common.delete')}
                                                title={t('common.delete')}
                                                className="h-7 w-7 p-0 text-rose-500"
                                                onClick={() =>
                                                    router.delete(
                                                        `/filters/${activeSubFilter.id}/subscriptions/${s.id}`,
                                                        { preserveScroll: true },
                                                    )
                                                }
                                            >
                                                <Trash2 className="h-3.5 w-3.5" />
                                            </Button>
                                        </div>
                                    ))
                                )}
                            </div>

                            <div className="space-y-2.5 rounded-lg bg-[var(--bg-subtle)] p-3">
                                <div className="font-semibold">{t('search.filters.addSubscription')}</div>
                                <div className="grid grid-cols-2 gap-2">
                                    <Select
                                        value={frequency}
                                        onValueChange={(v) => setFrequency(v as SubscriptionFrequency)}
                                    >
                                        <SelectTrigger className="h-8 text-xs">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="hourly">{t('ui.freqHourly')}</SelectItem>
                                            <SelectItem value="daily">{t('ui.freqDaily')}</SelectItem>
                                            <SelectItem value="weekly">{t('ui.freqWeekly')}</SelectItem>
                                            <SelectItem value="cron">{t('ui.freqCron')}</SelectItem>
                                        </SelectContent>
                                    </Select>
                                    <Select
                                        value={recipientType}
                                        onValueChange={(v) => setRecipientType(v as 'self' | 'group' | 'users')}
                                    >
                                        <SelectTrigger className="h-8 text-xs">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="self">{t('ui.recipientSelf')}</SelectItem>
                                            <SelectItem value="group">{t('projects.subjectGroup')}</SelectItem>
                                            <SelectItem value="users">
                                                {t('notificationSchemes.recipients.user')}
                                            </SelectItem>
                                        </SelectContent>
                                    </Select>
                                </div>
                                {frequency === 'cron' && (
                                    <Input
                                        value={cronExpr}
                                        onChange={(e) => setCronExpr(e.target.value)}
                                        placeholder="0 9 * * 1-5"
                                        className="h-8 font-mono text-xs"
                                    />
                                )}
                                {recipientType !== 'self' && (
                                    <Input
                                        value={recipientIdsText}
                                        onChange={(e) => setRecipientIdsText(e.target.value)}
                                        placeholder={t('search.filters.recipients')}
                                        className="h-8 text-xs"
                                    />
                                )}
                                <label className="flex items-center gap-2">
                                    <input
                                        type="checkbox"
                                        checked={emailWhenEmpty}
                                        onChange={(e) => setEmailWhenEmpty(e.target.checked)}
                                    />
                                    <span>{t('ui.emailWhenEmpty')}</span>
                                </label>
                                <Button size="sm" onClick={addSubscription}>
                                    {t('search.filters.addSubscription')}
                                </Button>
                            </div>
                        </div>
                    )}
                </DialogContent>
            </Dialog>
        </AppShell>
    );
}
