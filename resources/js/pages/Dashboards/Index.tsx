import { Head, Link, router, usePage } from '@inertiajs/react';
import { LayoutDashboard, Plus, Star, Trash2 } from 'lucide-react';
import { useState } from 'react';
import { EmptyState } from '@/components/empty/EmptyState';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import type { SharedPageProps } from '@/types/auth';
import type { DashboardLayout, DashboardShareScope, DashboardSummaryDto } from '@/types/search';
import type { GroupDto, Organization, TeamDto } from '@/types/org';

interface DashboardsIndexProps extends SharedPageProps {
    organization: Organization;
    dashboards: DashboardSummaryDto[];
    groups: GroupDto[];
    teams: TeamDto[];
}

export default function DashboardsIndex() {
    const { t } = useTranslation();
    const { dashboards, groups, teams } = usePage<DashboardsIndexProps>().props;

    const [createOpen, setCreateOpen] = useState(false);
    const [name, setName] = useState('');
    const [description, setDescription] = useState('');
    const [layout, setLayout] = useState<DashboardLayout>('2_col');
    const [shareScope, setShareScope] = useState<DashboardShareScope>('private');
    const [shareTargetId, setShareTargetId] = useState('');

    const handleCreate = () => {
        if (!name.trim()) return;
        router.post(
            '/dashboards',
            {
                name: name.trim(),
                description: description.trim() || null,
                layout,
                share_scope: shareScope,
                share_target_id:
                    shareScope === 'private' ||
                    shareScope === 'organization' ||
                    !shareTargetId ||
                    shareTargetId === '__none__'
                        ? null
                        : Number(shareTargetId),
            },
            {
                onSuccess: () => {
                    setCreateOpen(false);
                    setName('');
                    setDescription('');
                },
            },
        );
    };

    return (
        <AppShell>
            <Head title={t('search.dashboards.title')} />

            <div className="mx-auto max-w-6xl space-y-5 px-4 py-6 sm:px-6">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div>
                        <h1 className="text-xl font-semibold text-[var(--text-primary)]">
                            {t('search.dashboards.title')}
                        </h1>
                        <p className="text-xs text-[var(--text-muted)]">{t('search.dashboards.subtitle')}</p>
                    </div>
                    <Button size="sm" onClick={() => setCreateOpen(true)} className="gap-1.5 text-xs">
                        <Plus className="h-3.5 w-3.5" />
                        {t('search.dashboards.newDashboard')}
                    </Button>
                </div>

                {dashboards.length === 0 ? (
                    <EmptyState
                        variant="dashboards"
                        actionLabel={t('empty.dashboards.cta')}
                        onAction={() => setCreateOpen(true)}
                    />
                ) : (
                    <div className="grid grid-cols-1 gap-4 md:grid-cols-2 lg:grid-cols-3">
                        {dashboards.map((d) => (
                            <div
                                key={d.id}
                                className="flex flex-col justify-between rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4 shadow-xs transition-colors hover:border-[var(--accent-fg)]/40"
                            >
                                <div className="space-y-1.5">
                                    <div className="flex items-start justify-between gap-2">
                                        <Link
                                            href={`/dashboards/${d.id}`}
                                            className="flex items-center gap-2 text-sm font-semibold text-[var(--text-primary)] hover:text-[var(--accent-fg)] hover:underline"
                                        >
                                            <LayoutDashboard className="h-4 w-4 text-[var(--accent-fg)]" />
                                            <span>{d.name}</span>
                                        </Link>
                                        {d.is_favorite && (
                                            <Star className="h-4 w-4 shrink-0 text-amber-400" fill="currentColor" />
                                        )}
                                    </div>
                                    {d.description && (
                                        <p className="line-clamp-2 text-xs text-[var(--text-secondary)]">
                                            {d.description}
                                        </p>
                                    )}
                                </div>

                                <div className="mt-4 flex items-center justify-between border-t border-[var(--border-subtle)] pt-3 text-[11px] text-[var(--text-muted)]">
                                    <span>
                                        {d.owner_name} · {d.gadget_count} · {d.share_scope}
                                    </span>
                                    {d.can_edit && (
                                        <Button
                                            size="sm"
                                            variant="ghost"
                                            aria-label={t('common.delete')}
                                            className="h-6 w-6 p-0 text-[var(--danger-fg)]"
                                            onClick={() =>
                                                router.delete(`/dashboards/${d.id}`, { preserveScroll: true })
                                            }
                                        >
                                            <Trash2 className="h-3.5 w-3.5" />
                                        </Button>
                                    )}
                                </div>
                            </div>
                        ))}
                    </div>
                )}
            </div>

            <Dialog open={createOpen} onOpenChange={setCreateOpen}>
                <DialogContent>
                    <DialogHeader>
                        <DialogTitle>{t('search.dashboards.newDashboard')}</DialogTitle>
                    </DialogHeader>
                    <div className="space-y-3 text-xs">
                        <div>
                            <label className="mb-1 block font-medium">{t('common.name')}</label>
                            <Input value={name} onChange={(e) => setName(e.target.value)} />
                        </div>
                        <div>
                            <label className="mb-1 block font-medium">{t('common.description')}</label>
                            <Input value={description} onChange={(e) => setDescription(e.target.value)} />
                        </div>
                        <div className="grid grid-cols-2 gap-2">
                            <div>
                                <label className="mb-1 block font-medium">{t('search.dashboards.columnsCount')}</label>
                                <Select value={layout} onValueChange={(v) => setLayout(v as DashboardLayout)}>
                                    <SelectTrigger className="h-9 text-xs">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="1_col">{t('search.dashboards.col1')}</SelectItem>
                                        <SelectItem value="2_col">{t('search.dashboards.col2')}</SelectItem>
                                        <SelectItem value="2_col_left">{t('ui.wideLeft')}</SelectItem>
                                        <SelectItem value="2_col_right">{t('ui.wideRight')}</SelectItem>
                                        <SelectItem value="3_col">{t('search.dashboards.col3')}</SelectItem>
                                    </SelectContent>
                                </Select>
                            </div>
                            <div>
                                <label className="mb-1 block font-medium">{t('search.filters.sharing')}</label>
                                <Select
                                    value={shareScope}
                                    onValueChange={(v) => {
                                        setShareScope(v as DashboardShareScope);
                                        setShareTargetId('');
                                    }}
                                >
                                    <SelectTrigger className="h-9 text-xs">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="private">{t('search.dashboards.private')}</SelectItem>
                                        <SelectItem value="team">{t('search.filters.shareTeam')}</SelectItem>
                                        <SelectItem value="group">{t('search.filters.shareGroup')}</SelectItem>
                                        <SelectItem value="organization">{t('search.filters.shareOrg')}</SelectItem>
                                    </SelectContent>
                                </Select>
                            </div>
                        </div>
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
                        <div className="flex justify-end gap-2 pt-2">
                            <Button variant="outline" size="sm" onClick={() => setCreateOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button size="sm" onClick={handleCreate}>
                                {t('search.dashboards.newDashboard')}
                            </Button>
                        </div>
                    </div>
                </DialogContent>
            </Dialog>
        </AppShell>
    );
}
