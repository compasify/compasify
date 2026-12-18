import { Head, router } from '@inertiajs/react';
import { Eye, FolderGit2, Layers, Pencil, Plus, RefreshCw, RotateCcw, Trash2 } from 'lucide-react';
import { useEffect, useState } from 'react';
import { toast } from 'sonner';
import {
    AlertDialog,
    AlertDialogAction,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
} from '@/components/ui/alert-dialog';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Checkbox } from '@/components/ui/checkbox';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { OrgAdminLayout } from '@/layouts/OrgAdminLayout';
import { apiRequest } from '@/lib/http';
import type { Organization, Project } from '@/types/org';

const BUNDLE_VIEW_KEYS = [
    'board',
    'issues',
    'backlog',
    'timeline',
    'calendar',
    'forms',
    'inbox',
    'discovery',
    'financials',
    'governance',
    'whiteboard',
] as const;

type BundleViewKey = (typeof BUNDLE_VIEW_KEYS)[number];

const DEFAULT_SELECTED_VIEWS: BundleViewKey[] = ['board', 'issues', 'timeline', 'calendar'];

interface GovernanceBundleDto {
    id: number;
    name: string;
    description: string | null;
    version: number;
    bundle_config: Record<string, unknown>;
    project_ids: number[];
    bound_projects_count: number;
}

interface SyncRunDto {
    id: number;
    bundle_id: number;
    bundle_version: number;
    is_dry_run: boolean;
    status: 'previewed' | 'applied' | 'rolled_back';
    affected_projects_count: number;
    created_at: string;
}

interface PreviewReport {
    affected_projects_count: number;
    projects: {
        project_id: number;
        project_key: string;
        project_name: string;
        changes: { field: string; before: unknown; after: unknown }[];
    }[];
}

function parseEnabledViews(config: Record<string, unknown>): string[] {
    const raw = config.enabled_views;
    if (!Array.isArray(raw)) return DEFAULT_SELECTED_VIEWS;
    const valid = raw.filter((v): v is string => typeof v === 'string' && v.trim().length > 0);
    return valid.length > 0 ? valid : DEFAULT_SELECTED_VIEWS;
}

function parseDefaultAssignee(config: Record<string, unknown>): 'unassigned' | 'project_lead' {
    return config.default_assignee === 'project_lead' ? 'project_lead' : 'unassigned';
}

export default function GovernanceBundlesAdmin({
    organization,
    bundles: initialBundles,
    projects,
    syncRuns: initialRuns,
}: {
    organization: Organization;
    bundles: GovernanceBundleDto[];
    projects: Project[];
    syncRuns: SyncRunDto[];
}) {
    const { t } = useTranslation();
    const [bundles, setBundles] = useState<GovernanceBundleDto[]>(initialBundles);
    const [syncRuns, setSyncRuns] = useState<SyncRunDto[]>(initialRuns);

    useEffect(() => {
        setBundles(initialBundles);
    }, [initialBundles]);

    useEffect(() => {
        setSyncRuns(initialRuns);
    }, [initialRuns]);

    const [createOpen, setCreateOpen] = useState(false);
    const [name, setName] = useState('');
    const [description, setDescription] = useState('');
    const [selectedViews, setSelectedViews] = useState<string[]>(DEFAULT_SELECTED_VIEWS);
    const [defaultAssignee, setDefaultAssignee] = useState<'unassigned' | 'project_lead'>('unassigned');
    const [creating, setCreating] = useState(false);

    const [editTarget, setEditTarget] = useState<GovernanceBundleDto | null>(null);
    const [editName, setEditName] = useState('');
    const [editDescription, setEditDescription] = useState('');
    const [editViews, setEditViews] = useState<string[]>(DEFAULT_SELECTED_VIEWS);
    const [editDefaultAssignee, setEditDefaultAssignee] = useState<'unassigned' | 'project_lead'>('unassigned');
    const [updating, setUpdating] = useState(false);

    const [deleteTarget, setDeleteTarget] = useState<GovernanceBundleDto | null>(null);
    const [deleting, setDeleting] = useState(false);

    const [bindTarget, setBindTarget] = useState<GovernanceBundleDto | null>(null);
    const [selectedProjectIds, setSelectedProjectIds] = useState<number[]>([]);
    const [bindingBusy, setBindingBusy] = useState(false);

    const [previewReport, setPreviewReport] = useState<PreviewReport | null>(null);
    const [previewBundle, setPreviewBundle] = useState<GovernanceBundleDto | null>(null);

    const [rollbackTarget, setRollbackTarget] = useState<SyncRunDto | null>(null);
    const [rollingBack, setRollingBack] = useState(false);

    const [busyId, setBusyId] = useState<number | null>(null);

    const viewLabel = (viewKey: string): string => {
        const key = `projects.views.${viewKey}` as Parameters<typeof t>[0];
        return t(key);
    };

    const toggleView = (list: string[], viewKey: string, checked: boolean): string[] => {
        if (checked) {
            return list.includes(viewKey) ? list : [...list, viewKey];
        }
        return list.filter((v) => v !== viewKey);
    };

    const handleCreate = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!name.trim() || selectedViews.length === 0) return;
        setCreating(true);
        try {
            const res = await apiRequest('/admin/governance-bundles', {
                method: 'POST',
                fallbackError: t('errors.serverErrorTitle'),
                body: {
                    name: name.trim(),
                    description: description.trim() || null,
                    bundle_config: {
                        enabled_views: selectedViews,
                        default_assignee: defaultAssignee,
                    },
                },
            });
            if (!res.ok) {
                toast.error(res.error ?? t('errors.serverErrorTitle'));
                return;
            }
            setCreateOpen(false);
            setName('');
            setDescription('');
            setSelectedViews(DEFAULT_SELECTED_VIEWS);
            setDefaultAssignee('unassigned');
            toast.success(t('governanceBundles.createdToast'));
            router.reload({ only: ['bundles', 'syncRuns'] });
        } finally {
            setCreating(false);
        }
    };

    const openEdit = (bundle: GovernanceBundleDto) => {
        setEditTarget(bundle);
        setEditName(bundle.name);
        setEditDescription(bundle.description ?? '');
        setEditViews(parseEnabledViews(bundle.bundle_config));
        setEditDefaultAssignee(parseDefaultAssignee(bundle.bundle_config));
    };

    const handleUpdate = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!editTarget || !editName.trim() || editViews.length === 0) return;
        setUpdating(true);
        try {
            const res = await apiRequest(`/admin/governance-bundles/${editTarget.id}`, {
                method: 'PATCH',
                fallbackError: t('errors.serverErrorTitle'),
                body: {
                    name: editName.trim(),
                    description: editDescription.trim() || null,
                    bundle_config: {
                        ...editTarget.bundle_config,
                        enabled_views: editViews,
                        default_assignee: editDefaultAssignee,
                    },
                },
            });
            if (!res.ok) {
                toast.error(res.error ?? t('errors.serverErrorTitle'));
                return;
            }
            toast.success(t('governanceBundles.updatedToast'));
            setEditTarget(null);
            router.reload({ only: ['bundles', 'syncRuns'] });
        } finally {
            setUpdating(false);
        }
    };

    const handleDelete = async () => {
        if (!deleteTarget) return;
        setDeleting(true);
        try {
            const res = await apiRequest(`/admin/governance-bundles/${deleteTarget.id}`, {
                method: 'DELETE',
                fallbackError: t('errors.serverErrorTitle'),
            });
            if (!res.ok) {
                toast.error(res.error ?? t('errors.serverErrorTitle'));
                return;
            }
            toast.success(t('governanceBundles.deletedToast'));
            setDeleteTarget(null);
            router.reload({ only: ['bundles', 'syncRuns'] });
        } finally {
            setDeleting(false);
        }
    };

    const openBind = (bundle: GovernanceBundleDto) => {
        setBindTarget(bundle);
        setSelectedProjectIds([...bundle.project_ids]);
    };

    const handleBindSubmit = async () => {
        if (!bindTarget) return;
        const initialIds = bindTarget.project_ids;
        const addedIds = selectedProjectIds.filter((id) => !initialIds.includes(id));
        const removedIds = initialIds.filter((id) => !selectedProjectIds.includes(id));

        setBindingBusy(true);
        try {
            if (addedIds.length > 0) {
                const addRes = await apiRequest(`/admin/governance-bundles/${bindTarget.id}/projects`, {
                    method: 'POST',
                    fallbackError: t('errors.serverErrorTitle'),
                    body: { project_ids: addedIds },
                });
                if (!addRes.ok) {
                    toast.error(addRes.error ?? t('errors.serverErrorTitle'));
                    return;
                }
            }

            for (const pid of removedIds) {
                const delRes = await apiRequest(`/admin/governance-bundles/${bindTarget.id}/projects/${pid}`, {
                    method: 'DELETE',
                    fallbackError: t('errors.serverErrorTitle'),
                });
                if (!delRes.ok) {
                    toast.error(delRes.error ?? t('errors.serverErrorTitle'));
                    router.reload({ only: ['bundles'] });
                    return;
                }
            }

            const targetId = bindTarget.id;
            setBundles((prev) =>
                prev.map((b) =>
                    b.id === targetId
                        ? {
                              ...b,
                              project_ids: [...selectedProjectIds],
                              bound_projects_count: selectedProjectIds.length,
                          }
                        : b,
                ),
            );
            setBindTarget(null);
            toast.success(t('governanceBundles.boundToast'));
            router.reload({ only: ['bundles'] });
        } finally {
            setBindingBusy(false);
        }
    };

    const handlePreview = async (bundle: GovernanceBundleDto) => {
        setBusyId(bundle.id);
        try {
            const res = await apiRequest<{ run: SyncRunDto; impact_report: PreviewReport }>(
                `/admin/governance-bundles/${bundle.id}/preview`,
                {
                    method: 'POST',
                    fallbackError: t('errors.serverErrorTitle'),
                    body: {},
                },
            );
            if (!res.ok || !res.data) {
                toast.error(res.error ?? t('errors.serverErrorTitle'));
                return;
            }
            setPreviewBundle(bundle);
            setPreviewReport(res.data.impact_report);
            setSyncRuns((prev) => [res.data!.run, ...prev]);
        } finally {
            setBusyId(null);
        }
    };

    const handleSync = async (bundle: GovernanceBundleDto) => {
        setBusyId(bundle.id);
        try {
            const res = await apiRequest<{ run: SyncRunDto }>(`/admin/governance-bundles/${bundle.id}/sync`, {
                method: 'POST',
                fallbackError: t('errors.serverErrorTitle'),
                body: {},
            });
            if (!res.ok || !res.data) {
                toast.error(res.error ?? t('errors.serverErrorTitle'));
                return;
            }
            setSyncRuns((prev) => [res.data!.run, ...prev]);
            setPreviewReport(null);
            setPreviewBundle(null);
            toast.success(t('governanceBundles.syncedToast', { count: res.data.run.affected_projects_count }));
            router.reload({ only: ['syncRuns'] });
        } finally {
            setBusyId(null);
        }
    };

    const handleRollback = async () => {
        if (!rollbackTarget) return;
        const run = rollbackTarget;
        setRollingBack(true);
        setBusyId(run.id);
        try {
            const res = await apiRequest<{ run: SyncRunDto; restored_projects_count: number }>(
                `/admin/governance-bundles/${run.bundle_id}/rollback/${run.id}`,
                {
                    method: 'POST',
                    fallbackError: t('errors.serverErrorTitle'),
                    body: {},
                },
            );
            if (!res.ok || !res.data) {
                toast.error(res.error ?? t('errors.serverErrorTitle'));
                return;
            }
            setSyncRuns((prev) => prev.map((r) => (r.id === run.id ? res.data!.run : r)));
            setRollbackTarget(null);
            toast.success(t('governanceBundles.rolledBackToast', { count: res.data.restored_projects_count }));
            router.reload({ only: ['syncRuns'] });
        } finally {
            setRollingBack(false);
            setBusyId(null);
        }
    };

    return (
        <OrgAdminLayout maxWidth="max-w-5xl">
            <Head title={`${organization.name} · ${t('governanceBundles.title')}`} />
            <div className="space-y-6">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div>
                        <h1 className="flex items-center gap-2 text-2xl font-bold tracking-tight text-[var(--text-primary)]">
                            <Layers className="h-5 w-5 text-[var(--accent-fg)]" />
                            <span>{t('governanceBundles.title')}</span>
                        </h1>
                        <p className="text-sm text-[var(--text-muted)]">{t('governanceBundles.subtitle')}</p>
                    </div>
                    <Button type="button" size="sm" onClick={() => setCreateOpen(true)}>
                        <Plus className="h-4 w-4" />
                        <span>{t('governanceBundles.createButton')}</span>
                    </Button>
                </div>

                {bundles.length === 0 ? (
                    <Card>
                        <CardContent className="py-10 text-center text-sm text-[var(--text-muted)]">
                            {t('governanceBundles.empty')}
                        </CardContent>
                    </Card>
                ) : (
                    <div className="grid gap-4 md:grid-cols-2">
                        {bundles.map((bundle) => {
                            const views = parseEnabledViews(bundle.bundle_config);
                            const assigneePolicy = parseDefaultAssignee(bundle.bundle_config);
                            return (
                                <Card key={bundle.id}>
                                    <CardHeader className="space-y-1.5">
                                        <div className="flex items-start justify-between gap-2">
                                            <CardTitle className="text-base">{bundle.name}</CardTitle>
                                            <div className="flex items-center gap-1.5">
                                                <Badge variant="outline">
                                                    {t('governanceBundles.versionBadge', { version: bundle.version })}
                                                </Badge>
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant="ghost"
                                                    className="h-7 px-2"
                                                    onClick={() => openEdit(bundle)}
                                                    aria-label={t('governanceBundles.editButton')}
                                                    title={t('governanceBundles.editButton')}
                                                >
                                                    <Pencil className="h-3.5 w-3.5" />
                                                </Button>
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant="ghost"
                                                    className="h-7 px-2 text-[var(--danger-fg)] hover:text-[var(--danger-fg)]"
                                                    onClick={() => setDeleteTarget(bundle)}
                                                    aria-label={t('governanceBundles.deleteButton')}
                                                    title={t('governanceBundles.deleteButton')}
                                                >
                                                    <Trash2 className="h-3.5 w-3.5" />
                                                </Button>
                                            </div>
                                        </div>
                                        {bundle.description && <CardDescription>{bundle.description}</CardDescription>}
                                    </CardHeader>
                                    <CardContent className="space-y-3">
                                        <div className="flex flex-wrap items-center gap-1.5">
                                            {views.map((v) => (
                                                <Badge key={v} variant="default" className="text-[11px] font-normal">
                                                    {viewLabel(v)}
                                                </Badge>
                                            ))}
                                        </div>
                                        <div className="flex flex-wrap items-center justify-between gap-2 text-xs text-[var(--text-muted)]">
                                            <span>
                                                {t('governanceBundles.boundProjects', {
                                                    count: bundle.bound_projects_count,
                                                })}
                                            </span>
                                            <span>
                                                {assigneePolicy === 'project_lead'
                                                    ? t('projects.projectLead')
                                                    : t('projects.unassigned')}
                                            </span>
                                        </div>
                                        <div className="flex flex-wrap items-center gap-2">
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                onClick={() => openBind(bundle)}
                                            >
                                                <FolderGit2 className="h-3.5 w-3.5" />
                                                <span>{t('governanceBundles.bindProjectsButton')}</span>
                                            </Button>
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                disabled={busyId === bundle.id}
                                                onClick={() => void handlePreview(bundle)}
                                            >
                                                <Eye className="h-3.5 w-3.5" />
                                                <span>{t('governanceBundles.previewButton')}</span>
                                            </Button>
                                            <Button
                                                type="button"
                                                size="sm"
                                                disabled={busyId === bundle.id}
                                                onClick={() => void handleSync(bundle)}
                                            >
                                                <RefreshCw className="h-3.5 w-3.5" />
                                                <span>{t('governanceBundles.syncButton')}</span>
                                            </Button>
                                        </div>
                                    </CardContent>
                                </Card>
                            );
                        })}
                    </div>
                )}

                {syncRuns.length > 0 && (
                    <Card>
                        <CardHeader>
                            <CardTitle className="text-sm">{t('governanceBundles.syncHistoryTitle')}</CardTitle>
                        </CardHeader>
                        <CardContent className="divide-y divide-[var(--border-subtle)] p-0">
                            {syncRuns.map((run) => (
                                <div
                                    key={run.id}
                                    className="flex flex-wrap items-center justify-between gap-2 px-4 py-2.5 text-xs"
                                >
                                    <div className="flex items-center gap-2">
                                        <Badge
                                            variant={
                                                run.status === 'applied'
                                                    ? 'success'
                                                    : run.status === 'rolled_back'
                                                      ? 'warning'
                                                      : 'outline'
                                            }
                                        >
                                            {run.status === 'applied'
                                                ? t('governanceBundles.statusApplied')
                                                : run.status === 'rolled_back'
                                                  ? t('governanceBundles.statusRolledBack')
                                                  : t('governanceBundles.statusPreviewed')}
                                        </Badge>
                                        <span className="font-mono">v{run.bundle_version}</span>
                                        <span className="text-[var(--text-muted)]">
                                            {t('governanceBundles.affectedProjects', {
                                                count: run.affected_projects_count,
                                            })}
                                        </span>
                                    </div>
                                    {run.status === 'applied' && (
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="outline"
                                            disabled={busyId === run.id}
                                            onClick={() => setRollbackTarget(run)}
                                            className="h-7 gap-1 text-xs"
                                        >
                                            <RotateCcw className="h-3 w-3" />
                                            <span>{t('governanceBundles.rollbackButton')}</span>
                                        </Button>
                                    )}
                                </div>
                            ))}
                        </CardContent>
                    </Card>
                )}
            </div>

            <Dialog open={createOpen} onOpenChange={setCreateOpen}>
                <DialogContent className="max-w-lg">
                    <DialogHeader>
                        <DialogTitle>{t('governanceBundles.createTitle')}</DialogTitle>
                    </DialogHeader>
                    <form onSubmit={(e) => void handleCreate(e)} className="space-y-4">
                        <div className="space-y-1">
                            <Label>{t('governanceBundles.nameLabel')}</Label>
                            <Input value={name} onChange={(e) => setName(e.target.value)} required />
                        </div>
                        <div className="space-y-1">
                            <Label>{t('common.description')}</Label>
                            <Input value={description} onChange={(e) => setDescription(e.target.value)} />
                        </div>
                        <div className="space-y-2">
                            <Label>{t('governanceBundles.selectViewsLabel')}</Label>
                            <div className="grid grid-cols-2 gap-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)] p-3 sm:grid-cols-3">
                                {BUNDLE_VIEW_KEYS.map((viewKey) => {
                                    const checked = selectedViews.includes(viewKey);
                                    return (
                                        <label
                                            key={viewKey}
                                            className="flex cursor-pointer items-center gap-2 text-xs text-[var(--text-primary)]"
                                        >
                                            <Checkbox
                                                checked={checked}
                                                onCheckedChange={(c) =>
                                                    setSelectedViews((prev) => toggleView(prev, viewKey, c === true))
                                                }
                                            />
                                            <span className="truncate">{viewLabel(viewKey)}</span>
                                        </label>
                                    );
                                })}
                            </div>
                        </div>
                        <div className="space-y-1">
                            <Label>{t('governanceBundles.defaultAssigneeLabel')}</Label>
                            <Select
                                value={defaultAssignee}
                                onValueChange={(v) => setDefaultAssignee(v as 'unassigned' | 'project_lead')}
                            >
                                <SelectTrigger>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="unassigned">{t('projects.unassigned')}</SelectItem>
                                    <SelectItem value="project_lead">{t('projects.projectLead')}</SelectItem>
                                </SelectContent>
                            </Select>
                        </div>
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setCreateOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={creating || !name.trim() || selectedViews.length === 0}>
                                {creating ? t('common.creating') : t('common.create')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            <Dialog open={editTarget !== null} onOpenChange={(o) => !o && setEditTarget(null)}>
                <DialogContent className="max-w-lg">
                    <DialogHeader>
                        <DialogTitle>{t('governanceBundles.editTitle')}</DialogTitle>
                    </DialogHeader>
                    <form onSubmit={(e) => void handleUpdate(e)} className="space-y-4">
                        <div className="space-y-1">
                            <Label>{t('governanceBundles.nameLabel')}</Label>
                            <Input value={editName} onChange={(e) => setEditName(e.target.value)} required />
                        </div>
                        <div className="space-y-1">
                            <Label>{t('common.description')}</Label>
                            <Input value={editDescription} onChange={(e) => setEditDescription(e.target.value)} />
                        </div>
                        <div className="space-y-2">
                            <Label>{t('governanceBundles.selectViewsLabel')}</Label>
                            <div className="grid grid-cols-2 gap-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)] p-3 sm:grid-cols-3">
                                {BUNDLE_VIEW_KEYS.map((viewKey) => {
                                    const checked = editViews.includes(viewKey);
                                    return (
                                        <label
                                            key={viewKey}
                                            className="flex cursor-pointer items-center gap-2 text-xs text-[var(--text-primary)]"
                                        >
                                            <Checkbox
                                                checked={checked}
                                                onCheckedChange={(c) =>
                                                    setEditViews((prev) => toggleView(prev, viewKey, c === true))
                                                }
                                            />
                                            <span className="truncate">{viewLabel(viewKey)}</span>
                                        </label>
                                    );
                                })}
                            </div>
                        </div>
                        <div className="space-y-1">
                            <Label>{t('governanceBundles.defaultAssigneeLabel')}</Label>
                            <Select
                                value={editDefaultAssignee}
                                onValueChange={(v) => setEditDefaultAssignee(v as 'unassigned' | 'project_lead')}
                            >
                                <SelectTrigger>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="unassigned">{t('projects.unassigned')}</SelectItem>
                                    <SelectItem value="project_lead">{t('projects.projectLead')}</SelectItem>
                                </SelectContent>
                            </Select>
                        </div>
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setEditTarget(null)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={updating || !editName.trim() || editViews.length === 0}>
                                {updating ? t('common.saving') : t('common.save')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            <Dialog open={bindTarget !== null} onOpenChange={(o) => !o && setBindTarget(null)}>
                <DialogContent className="max-w-md">
                    <DialogHeader>
                        <DialogTitle>{t('governanceBundles.bindTitle')}</DialogTitle>
                    </DialogHeader>
                    <div className="max-h-72 space-y-2 overflow-y-auto py-1">
                        {projects.length === 0 ? (
                            <p className="py-4 text-center text-sm text-[var(--text-muted)]">{t('common.noResults')}</p>
                        ) : (
                            projects.map((p) => {
                                const checked = selectedProjectIds.includes(p.id);
                                return (
                                    <label key={p.id} className="flex cursor-pointer items-center gap-2.5 text-sm">
                                        <Checkbox
                                            checked={checked}
                                            onCheckedChange={(c) => {
                                                setSelectedProjectIds((prev) =>
                                                    c === true
                                                        ? prev.includes(p.id)
                                                            ? prev
                                                            : [...prev, p.id]
                                                        : prev.filter((id) => id !== p.id),
                                                );
                                            }}
                                        />
                                        <span className="font-mono text-xs text-[var(--text-muted)]">{p.key}</span>
                                        <span className="text-[var(--text-primary)]">{p.name}</span>
                                    </label>
                                );
                            })
                        )}
                    </div>
                    <div className="flex justify-end gap-2">
                        <Button type="button" variant="ghost" onClick={() => setBindTarget(null)}>
                            {t('common.cancel')}
                        </Button>
                        <Button type="button" disabled={bindingBusy} onClick={() => void handleBindSubmit()}>
                            {bindingBusy ? t('common.saving') : t('common.save')}
                        </Button>
                    </div>
                </DialogContent>
            </Dialog>

            <Dialog
                open={previewReport !== null}
                onOpenChange={(o) => {
                    if (!o) {
                        setPreviewReport(null);
                        setPreviewBundle(null);
                    }
                }}
            >
                <DialogContent className="max-w-lg">
                    <DialogHeader>
                        <DialogTitle>{t('governanceBundles.previewTitle')}</DialogTitle>
                    </DialogHeader>
                    {previewReport && (
                        <div className="space-y-3 text-xs">
                            <p className="font-medium text-[var(--text-primary)]">
                                {t('governanceBundles.affectedProjects', {
                                    count: previewReport.affected_projects_count,
                                })}
                            </p>
                            <div className="max-h-72 space-y-2 overflow-y-auto">
                                {previewReport.projects.length === 0 ? (
                                    <p className="py-4 text-center text-[var(--text-muted)]">
                                        {t('governanceBundles.noChanges')}
                                    </p>
                                ) : (
                                    previewReport.projects.map((p) => (
                                        <div
                                            key={p.project_id}
                                            className="rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)] p-2.5"
                                        >
                                            <p className="font-semibold text-[var(--text-primary)]">
                                                {p.project_key} · {p.project_name}
                                            </p>
                                            {p.changes.length === 0 ? (
                                                <p className="mt-1 text-[var(--text-muted)]">
                                                    {t('governanceBundles.noChanges')}
                                                </p>
                                            ) : (
                                                <ul className="mt-1 space-y-0.5 font-mono text-[11px] text-[var(--text-secondary)]">
                                                    {p.changes.map((c, i) => (
                                                        <li key={i}>
                                                            {c.field}: {JSON.stringify(c.before)} →{' '}
                                                            {JSON.stringify(c.after)}
                                                        </li>
                                                    ))}
                                                </ul>
                                            )}
                                        </div>
                                    ))
                                )}
                            </div>
                            {previewBundle && (
                                <div className="flex justify-end gap-2 pt-2">
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        onClick={() => {
                                            setPreviewReport(null);
                                            setPreviewBundle(null);
                                        }}
                                    >
                                        {t('common.close')}
                                    </Button>
                                    <Button
                                        type="button"
                                        disabled={busyId === previewBundle.id}
                                        onClick={() => void handleSync(previewBundle)}
                                    >
                                        <RefreshCw className="h-3.5 w-3.5" />
                                        <span>{t('governanceBundles.syncFromPreview')}</span>
                                    </Button>
                                </div>
                            )}
                        </div>
                    )}
                </DialogContent>
            </Dialog>

            <AlertDialog open={deleteTarget !== null} onOpenChange={(o) => !o && !deleting && setDeleteTarget(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('governanceBundles.deleteConfirmTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>{t('governanceBundles.deleteConfirmDesc')}</AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel disabled={deleting}>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction
                            disabled={deleting}
                            onClick={(e) => {
                                e.preventDefault();
                                void handleDelete();
                            }}
                        >
                            {t('governanceBundles.deleteButton')}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>

            <AlertDialog
                open={rollbackTarget !== null}
                onOpenChange={(o) => !o && !rollingBack && setRollbackTarget(null)}
            >
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('governanceBundles.rollbackConfirmTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>{t('governanceBundles.rollbackConfirmDesc')}</AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel disabled={rollingBack}>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction
                            disabled={rollingBack}
                            onClick={(e) => {
                                e.preventDefault();
                                void handleRollback();
                            }}
                        >
                            {t('governanceBundles.rollbackButton')}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </OrgAdminLayout>
    );
}
