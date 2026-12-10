import { Head, Link, router, usePage } from '@inertiajs/react';
import { LayoutDashboard, Plus, Star, Trash2 } from 'lucide-react';
import { useState } from 'react';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { AppShell } from '@/layouts/AppShell';
import { useTranslation } from '@/i18n';
import type { SharedPageProps } from '@/types/auth';
import type { DashboardLayout, DashboardShareScope, DashboardSummaryDto } from '@/types/m3';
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
                    shareScope === 'private' || shareScope === 'organization' || !shareTargetId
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
            <Head title={t('m3.dashboards.title')} />

            <div className="mx-auto max-w-6xl space-y-5 px-4 py-6 sm:px-6">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div>
                        <h1 className="text-xl font-semibold text-[var(--text-primary)]">{t('m3.dashboards.title')}</h1>
                        <p className="text-xs text-[var(--text-muted)]">{t('m3.dashboards.subtitle')}</p>
                    </div>
                    <Button size="sm" onClick={() => setCreateOpen(true)} className="gap-1.5 text-xs">
                        <Plus className="h-3.5 w-3.5" />
                        {t('m3.dashboards.newDashboard')}
                    </Button>
                </div>

                {dashboards.length === 0 ? (
                    <div className="rounded-xl border border-dashed border-[var(--border-subtle)] bg-[var(--bg-surface)] p-12 text-center text-sm text-[var(--text-muted)]">
                        {t('m3.dashboards.noDashboards')}
                    </div>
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
                                        {d.owner_name} · {d.gadget_count} gadgets · {d.share_scope}
                                    </span>
                                    {d.can_edit && (
                                        <Button
                                            size="sm"
                                            variant="ghost"
                                            className="h-6 w-6 p-0 text-rose-500"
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
                        <DialogTitle>{t('m3.dashboards.newDashboard')}</DialogTitle>
                    </DialogHeader>
                    <div className="space-y-3 text-xs">
                        <div>
                            <label className="mb-1 block font-medium">Name</label>
                            <Input value={name} onChange={(e) => setName(e.target.value)} />
                        </div>
                        <div>
                            <label className="mb-1 block font-medium">Description</label>
                            <Input value={description} onChange={(e) => setDescription(e.target.value)} />
                        </div>
                        <div className="grid grid-cols-2 gap-2">
                            <div>
                                <label className="mb-1 block font-medium">{t('m3.dashboards.columnsCount')}</label>
                                <select
                                    value={layout}
                                    onChange={(e) => setLayout(e.target.value as DashboardLayout)}
                                    className="h-9 w-full rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 text-xs"
                                >
                                    <option value="1_col">{t('m3.dashboards.col1')}</option>
                                    <option value="2_col">{t('m3.dashboards.col2')}</option>
                                    <option value="2_col_left">2 Columns (Wide Left)</option>
                                    <option value="2_col_right">2 Columns (Wide Right)</option>
                                    <option value="3_col">{t('m3.dashboards.col3')}</option>
                                </select>
                            </div>
                            <div>
                                <label className="mb-1 block font-medium">Sharing</label>
                                <select
                                    value={shareScope}
                                    onChange={(e) => {
                                        setShareScope(e.target.value as DashboardShareScope);
                                        setShareTargetId('');
                                    }}
                                    className="h-9 w-full rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 text-xs"
                                >
                                    <option value="private">{t('m3.dashboards.private')}</option>
                                    <option value="team">Team</option>
                                    <option value="group">Group</option>
                                    <option value="organization">Organization</option>
                                </select>
                            </div>
                        </div>
                        {shareScope === 'team' && (
                            <select
                                value={shareTargetId}
                                onChange={(e) => setShareTargetId(e.target.value)}
                                className="h-9 w-full rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 text-xs"
                            >
                                <option value="">Select team...</option>
                                {teams.map((tm) => (
                                    <option key={tm.id} value={tm.id}>
                                        {tm.name}
                                    </option>
                                ))}
                            </select>
                        )}
                        {shareScope === 'group' && (
                            <select
                                value={shareTargetId}
                                onChange={(e) => setShareTargetId(e.target.value)}
                                className="h-9 w-full rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 text-xs"
                            >
                                <option value="">Select group...</option>
                                {groups.map((g) => (
                                    <option key={g.id} value={g.id}>
                                        {g.name}
                                    </option>
                                ))}
                            </select>
                        )}
                        <div className="flex justify-end gap-2 pt-2">
                            <Button variant="outline" size="sm" onClick={() => setCreateOpen(false)}>
                                Cancel
                            </Button>
                            <Button size="sm" onClick={handleCreate}>
                                {t('m3.dashboards.newDashboard')}
                            </Button>
                        </div>
                    </div>
                </DialogContent>
            </Dialog>
        </AppShell>
    );
}
