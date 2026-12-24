import { Head, router } from '@inertiajs/react';
import { Eye, FolderGit2, Layers, Pencil, Plus, RefreshCw, RotateCcw, Trash2 } from 'lucide-react';
import { type FormEvent, useEffect, useId, useState } from 'react';
import { toast } from 'sonner';
import { EmptyState } from '@/components/empty/EmptyState';
import {
    SettingsCard,
    SettingsField,
    SettingsPageHeader,
    SettingsRow,
    SettingsRows,
} from '@/components/settings/SettingsPrimitives';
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
import { Checkbox } from '@/components/ui/checkbox';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { type TranslationKey, useTranslation } from '@/i18n';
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
type DefaultAssignee = 'unassigned' | 'project_lead';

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

function parseDefaultAssignee(config: Record<string, unknown>): DefaultAssignee {
    return config.default_assignee === 'project_lead' ? 'project_lead' : 'unassigned';
}

function toggleView(list: string[], viewKey: string, checked: boolean): string[] {
    if (checked) {
        return list.includes(viewKey) ? list : [...list, viewKey];
    }
    return list.filter((v) => v !== viewKey);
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
    const { t, locale } = useTranslation();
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
    const [defaultAssignee, setDefaultAssignee] = useState<DefaultAssignee>('unassigned');
    const [creating, setCreating] = useState(false);

    const [editTarget, setEditTarget] = useState<GovernanceBundleDto | null>(null);
    const [editName, setEditName] = useState('');
    const [editDescription, setEditDescription] = useState('');
    const [editViews, setEditViews] = useState<string[]>(DEFAULT_SELECTED_VIEWS);
    const [editDefaultAssignee, setEditDefaultAssignee] = useState<DefaultAssignee>('unassigned');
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

    const viewLabel = (viewKey: string): string => t(`projects.views.${viewKey}` as TranslationKey);

    const assigneeLabel = (value: unknown): string =>
        value === 'project_lead' ? t('projects.projectLead') : t('projects.unassigned');

    const changeFieldLabel = (field: string): string => {
        const key = `governanceBundles.changeFields.${field}`;
        const label = t(key as TranslationKey);
        return label === key ? field : label;
    };

    const changeValue = (field: string, value: unknown): string => {
        if (value === null || value === undefined) return t('common.none');
        if (field === 'enabled_views' && Array.isArray(value)) return value.map((v) => viewLabel(String(v))).join(', ');
        if (field === 'default_assignee') return assigneeLabel(value);
        return typeof value === 'string' || typeof value === 'number' ? `#${value}` : JSON.stringify(value);
    };

    const handleCreate = async (e: FormEvent) => {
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

    const handleUpdate = async (e: FormEvent) => {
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
        <OrgAdminLayout>
            <Head title={`${organization.name} · ${t('governanceBundles.title')}`} />
            <SettingsPageHeader
                icon={Layers}
                title={t('governanceBundles.title')}
                subtitle={t('governanceBundles.subtitle')}
            />
            <div className="space-y-6">
                {bundles.length === 0 ? (
                    <EmptyState
                        variant="generic"
                        title={t('governanceBundles.empty')}
                        description={t('governanceBundles.subtitle')}
                        actionLabel={t('governanceBundles.createButton')}
                        onAction={() => setCreateOpen(true)}
                    />
                ) : (
                    <SettingsCard
                        title={t('governanceBundles.listTitle')}
                        count={bundles.length}
                        action={
                            <Button type="button" size="sm" onClick={() => setCreateOpen(true)}>
                                <Plus className="h-4 w-4" />
                                <span>{t('governanceBundles.createButton')}</span>
                            </Button>
                        }
                    >
                        <SettingsRows>
                            {bundles.map((bundle) => (
                                <SettingsRow
                                    key={bundle.id}
                                    icon={Layers}
                                    title={bundle.name}
                                    meta={
                                        <span className="text-xs font-normal text-[var(--text-muted)]">
                                            {t('governanceBundles.versionBadge', { version: bundle.version })}
                                        </span>
                                    }
                                    description={
                                        <>
                                            {bundle.description && <p>{bundle.description}</p>}
                                            <p className="mt-0.5 flex flex-wrap gap-x-3">
                                                <span>
                                                    {t('governanceBundles.boundProjects', {
                                                        count: bundle.bound_projects_count,
                                                    })}
                                                </span>
                                                <span>
                                                    {t('governanceBundles.defaultAssigneeLabel')}:{' '}
                                                    {assigneeLabel(parseDefaultAssignee(bundle.bundle_config))}
                                                </span>
                                            </p>
                                            <p className="mt-0.5">
                                                {t('governanceBundles.selectViewsLabel')}:{' '}
                                                {parseEnabledViews(bundle.bundle_config).map(viewLabel).join(', ')}
                                            </p>
                                        </>
                                    }
                                    actions={
                                        <>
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
                                                variant="outline"
                                                disabled={busyId === bundle.id}
                                                onClick={() => void handleSync(bundle)}
                                            >
                                                <RefreshCw className="h-3.5 w-3.5" />
                                                <span>{t('governanceBundles.syncButton')}</span>
                                            </Button>
                                            <Button
                                                type="button"
                                                size="icon"
                                                variant="ghost"
                                                onClick={() => openEdit(bundle)}
                                                aria-label={`${t('governanceBundles.editButton')}: ${bundle.name}`}
                                                title={t('governanceBundles.editButton')}
                                            >
                                                <Pencil className="h-4 w-4" />
                                            </Button>
                                            <Button
                                                type="button"
                                                size="icon"
                                                variant="ghost"
                                                className="text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                                                onClick={() => setDeleteTarget(bundle)}
                                                aria-label={`${t('governanceBundles.deleteButton')}: ${bundle.name}`}
                                                title={t('governanceBundles.deleteButton')}
                                            >
                                                <Trash2 className="h-4 w-4" />
                                            </Button>
                                        </>
                                    }
                                />
                            ))}
                        </SettingsRows>
                    </SettingsCard>
                )}

                {syncRuns.length > 0 && (
                    <SettingsCard title={t('governanceBundles.syncHistoryTitle')} count={syncRuns.length}>
                        <SettingsRows>
                            {syncRuns.map((run) => (
                                <SettingsRow
                                    key={run.id}
                                    title={bundles.find((b) => b.id === run.bundle_id)?.name ?? `#${run.bundle_id}`}
                                    meta={
                                        <>
                                            <span className="text-xs font-normal text-[var(--text-muted)]">
                                                {t('governanceBundles.versionBadge', { version: run.bundle_version })}
                                            </span>
                                            <Badge
                                                variant={
                                                    run.status === 'applied'
                                                        ? 'success'
                                                        : run.status === 'rolled_back'
                                                          ? 'warning'
                                                          : 'default'
                                                }
                                            >
                                                {run.status === 'applied'
                                                    ? t('governanceBundles.statusApplied')
                                                    : run.status === 'rolled_back'
                                                      ? t('governanceBundles.statusRolledBack')
                                                      : t('governanceBundles.statusPreviewed')}
                                            </Badge>
                                        </>
                                    }
                                    description={
                                        <span className="flex flex-wrap gap-x-3">
                                            <span>{new Date(run.created_at).toLocaleString(locale)}</span>
                                            <span>
                                                {t('governanceBundles.runProjects', {
                                                    count: run.affected_projects_count,
                                                })}
                                            </span>
                                        </span>
                                    }
                                    actions={
                                        run.status === 'applied' && (
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                disabled={busyId === run.id}
                                                onClick={() => setRollbackTarget(run)}
                                            >
                                                <RotateCcw className="h-3.5 w-3.5" />
                                                <span>{t('governanceBundles.rollbackButton')}</span>
                                            </Button>
                                        )
                                    }
                                />
                            ))}
                        </SettingsRows>
                    </SettingsCard>
                )}
            </div>

            <Dialog open={createOpen} onOpenChange={setCreateOpen}>
                <DialogContent
                    header={
                        <DialogHeader>
                            <DialogTitle>{t('governanceBundles.createTitle')}</DialogTitle>
                        </DialogHeader>
                    }
                >
                    <form onSubmit={(e) => void handleCreate(e)} className="space-y-4">
                        <BundleFields
                            name={name}
                            onNameChange={setName}
                            description={description}
                            onDescriptionChange={setDescription}
                            views={selectedViews}
                            onViewToggle={(viewKey, checked) =>
                                setSelectedViews((prev) => toggleView(prev, viewKey, checked))
                            }
                            defaultAssignee={defaultAssignee}
                            onDefaultAssigneeChange={setDefaultAssignee}
                            viewLabel={viewLabel}
                        />
                        <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                            <Button type="button" variant="outline" onClick={() => setCreateOpen(false)}>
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
                <DialogContent
                    header={
                        <DialogHeader>
                            <DialogTitle>{t('governanceBundles.editTitle')}</DialogTitle>
                        </DialogHeader>
                    }
                >
                    <form onSubmit={(e) => void handleUpdate(e)} className="space-y-4">
                        <BundleFields
                            name={editName}
                            onNameChange={setEditName}
                            description={editDescription}
                            onDescriptionChange={setEditDescription}
                            views={editViews}
                            onViewToggle={(viewKey, checked) =>
                                setEditViews((prev) => toggleView(prev, viewKey, checked))
                            }
                            defaultAssignee={editDefaultAssignee}
                            onDefaultAssigneeChange={setEditDefaultAssignee}
                            viewLabel={viewLabel}
                        />
                        <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                            <Button type="button" variant="outline" onClick={() => setEditTarget(null)}>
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
                        {bindTarget && <DialogDescription>{bindTarget.name}</DialogDescription>}
                    </DialogHeader>
                    <div className="-mx-2 max-h-[50dvh] overflow-y-auto scrollbar-thin">
                        {projects.length === 0 ? (
                            <p className="py-4 text-center text-sm text-[var(--text-muted)]">{t('common.noResults')}</p>
                        ) : (
                            projects.map((p) => {
                                const checked = selectedProjectIds.includes(p.id);
                                return (
                                    <label
                                        key={p.id}
                                        className="flex min-h-9 cursor-pointer items-center gap-2.5 rounded-md px-2 py-1.5 text-sm hover:bg-[var(--bg-hover)]"
                                    >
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
                    <div className="mt-4 flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                        <Button type="button" variant="outline" onClick={() => setBindTarget(null)}>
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
                        {previewReport && (
                            <DialogDescription>
                                {t('governanceBundles.affectedProjects', {
                                    count: previewReport.affected_projects_count,
                                })}
                            </DialogDescription>
                        )}
                    </DialogHeader>
                    {previewReport && (
                        <div className="text-xs">
                            {previewReport.projects.length === 0 ? (
                                <p className="py-6 text-center text-sm text-[var(--text-muted)]">
                                    {t('governanceBundles.noChanges')}
                                </p>
                            ) : (
                                <ul className="max-h-[50dvh] divide-y divide-[var(--border-subtle)] overflow-y-auto border-y border-[var(--border-subtle)] scrollbar-thin">
                                    {previewReport.projects.map((p) => (
                                        <li key={p.project_id} className="py-3">
                                            <p className="text-sm font-medium wrap-anywhere text-[var(--text-primary)]">
                                                {p.project_key} · {p.project_name}
                                            </p>
                                            {p.changes.length === 0 ? (
                                                <p className="mt-1 text-[var(--text-muted)]">
                                                    {t('governanceBundles.noChanges')}
                                                </p>
                                            ) : (
                                                <dl className="mt-1 space-y-1.5">
                                                    {p.changes.map((c) => (
                                                        <div key={c.field}>
                                                            <dt className="text-[var(--text-muted)]">
                                                                {changeFieldLabel(c.field)}
                                                            </dt>
                                                            <dd className="wrap-anywhere text-[var(--text-secondary)]">
                                                                {changeValue(c.field, c.before)} →{' '}
                                                                {changeValue(c.field, c.after)}
                                                            </dd>
                                                        </div>
                                                    ))}
                                                </dl>
                                            )}
                                        </li>
                                    ))}
                                </ul>
                            )}
                            {previewBundle && (
                                <div className="mt-4 flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                                    <Button
                                        type="button"
                                        variant="outline"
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
                        <AlertDialogDescription>
                            {deleteTarget && (
                                <span className="mb-1 block font-medium wrap-anywhere text-[var(--text-primary)]">
                                    {deleteTarget.name}
                                </span>
                            )}
                            {t('governanceBundles.deleteConfirmDesc')}
                        </AlertDialogDescription>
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

function BundleFields({
    name,
    onNameChange,
    description,
    onDescriptionChange,
    views,
    onViewToggle,
    defaultAssignee,
    onDefaultAssigneeChange,
    viewLabel,
}: {
    name: string;
    onNameChange: (value: string) => void;
    description: string;
    onDescriptionChange: (value: string) => void;
    views: string[];
    onViewToggle: (viewKey: string, checked: boolean) => void;
    defaultAssignee: DefaultAssignee;
    onDefaultAssigneeChange: (value: DefaultAssignee) => void;
    viewLabel: (viewKey: string) => string;
}) {
    const { t } = useTranslation();
    const id = useId();
    return (
        <>
            <SettingsField id={`${id}-name`} label={t('governanceBundles.nameLabel')}>
                <Input id={`${id}-name`} value={name} onChange={(e) => onNameChange(e.target.value)} required />
            </SettingsField>
            <SettingsField id={`${id}-description`} label={t('common.description')}>
                <Input
                    id={`${id}-description`}
                    value={description}
                    onChange={(e) => onDescriptionChange(e.target.value)}
                />
            </SettingsField>
            <fieldset className="min-w-0">
                <legend className="mb-1 text-xs font-semibold text-[var(--text-secondary)]">
                    {t('governanceBundles.selectViewsLabel')}
                </legend>
                <div className="grid grid-cols-2 gap-x-3 sm:grid-cols-3">
                    {BUNDLE_VIEW_KEYS.map((viewKey) => (
                        <label
                            key={viewKey}
                            className="flex min-h-9 min-w-0 cursor-pointer items-center gap-2 text-sm text-[var(--text-primary)]"
                        >
                            <Checkbox
                                checked={views.includes(viewKey)}
                                onCheckedChange={(c) => onViewToggle(viewKey, c === true)}
                            />
                            <span className="truncate">{viewLabel(viewKey)}</span>
                        </label>
                    ))}
                </div>
            </fieldset>
            <SettingsField id={`${id}-assignee`} label={t('governanceBundles.defaultAssigneeLabel')}>
                <Select value={defaultAssignee} onValueChange={(v) => onDefaultAssigneeChange(v as DefaultAssignee)}>
                    <SelectTrigger id={`${id}-assignee`}>
                        <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                        <SelectItem value="unassigned">{t('projects.unassigned')}</SelectItem>
                        <SelectItem value="project_lead">{t('projects.projectLead')}</SelectItem>
                    </SelectContent>
                </Select>
            </SettingsField>
        </>
    );
}
