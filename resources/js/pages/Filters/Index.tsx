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
import type { FilterShareScope, SavedFilterDto, SubscriptionFrequency } from '@/types/search';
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
    const { auth, filters, projects, groups, teams } = usePage<FiltersPageProps>().props;
    const currentUserId = auth.user?.id;

    const [tab, setTab] = useState<'mine' | 'favorites' | 'shared'>('mine');
    const [editingFilter, setEditingFilter] = useState<SavedFilterDto | null>(null);
    const [formOpen, setFormOpen] = useState(false);

    // Filter form state
    const [name, setName] = useState('');
    const [description, setDescription] = useState('');
    const [jql, setJql] = useState('ORDER BY updated DESC');
    const [shareScope, setShareScope] = useState<FilterShareScope>('private');
    const [shareTargetId, setShareTargetId] = useState<string>('');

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
        return filters.filter((f) => f.share_scope !== 'private');
    }, [filters, tab, currentUserId]);

    const openCreate = () => {
        setEditingFilter(null);
        setName('');
        setDescription('');
        setJql('ORDER BY updated DESC');
        setShareScope('private');
        setShareTargetId('');
        setFormOpen(true);
    };

    const openEdit = (f: SavedFilterDto) => {
        setEditingFilter(f);
        setName(f.name);
        setDescription(f.description ?? '');
        setJql(f.jql);
        setShareScope(f.share_scope);
        setShareTargetId(f.share_target_id ? String(f.share_target_id) : '');
        setFormOpen(true);
    };

    const saveFilter = () => {
        if (!name.trim() || !jql.trim()) return;
        const payload = {
            name: name.trim(),
            description: description.trim() || null,
            jql: jql.trim(),
            share_scope: shareScope,
            share_target_id:
                shareScope === 'private' ||
                shareScope === 'organization' ||
                !shareTargetId ||
                shareTargetId === '__none__'
                    ? null
                    : Number(shareTargetId),
        };
        if (editingFilter) {
            router.patch(`/filters/${editingFilter.id}`, payload, {
                onSuccess: () => setFormOpen(false),
            });
        } else {
            router.post('/filters', payload, {
                onSuccess: () => setFormOpen(false),
            });
        }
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
                                        </span>
                                        {f.owner_name && (
                                            <span className="text-[11px] text-[var(--text-muted)]">
                                                {t('ui.filterByOwner', { name: f.owner_name })}
                                            </span>
                                        )}
                                    </div>
                                    {f.description && (
                                        <p className="text-xs text-[var(--text-secondary)]">{f.description}</p>
                                    )}
                                    <p className="truncate font-mono text-[11px] text-[var(--text-muted)]">{f.jql}</p>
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
                                            <Button
                                                size="sm"
                                                variant="ghost"
                                                onClick={() => deleteFilter(f)}
                                                className="h-8 w-8 p-0 text-rose-500"
                                            >
                                                <Trash2 className="h-3.5 w-3.5" />
                                            </Button>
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
                            <label className="mb-1 block font-medium">{t('search.filters.jql')}</label>
                            <Input value={jql} onChange={(e) => setJql(e.target.value)} className="font-mono" />
                        </div>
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
                                    <SelectItem value="project">{t('search.filters.shareProject')}</SelectItem>
                                    <SelectItem value="group">{t('search.filters.shareGroup')}</SelectItem>
                                    <SelectItem value="team">{t('search.filters.shareTeam')}</SelectItem>
                                    <SelectItem value="organization">{t('search.filters.shareOrg')}</SelectItem>
                                </SelectContent>
                            </Select>
                        </div>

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

                        <div className="flex justify-end gap-2 pt-2">
                            <Button variant="outline" size="sm" onClick={() => setFormOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button size="sm" onClick={saveFilter}>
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
