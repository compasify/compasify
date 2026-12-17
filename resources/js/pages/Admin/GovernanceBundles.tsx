import { Head, router } from '@inertiajs/react';
import { Eye, FolderGit2, Layers, Plus, RefreshCw, RotateCcw } from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';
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
import { buildJsonHeaders } from '@/lib/http';
import type { Organization, Project } from '@/types/org';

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
    const [createOpen, setCreateOpen] = useState(false);
    const [name, setName] = useState('');
    const [description, setDescription] = useState('');
    const [viewsCsv, setViewsCsv] = useState('board, list, timeline, calendar');
    const [defaultAssignee, setDefaultAssignee] = useState<'unassigned' | 'project_lead'>('unassigned');

    const [bindTarget, setBindTarget] = useState<GovernanceBundleDto | null>(null);
    const [selectedProjectIds, setSelectedProjectIds] = useState<number[]>([]);
    const [previewReport, setPreviewReport] = useState<PreviewReport | null>(null);
    const [busyId, setBusyId] = useState<number | null>(null);

    const handleCreate = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!name.trim()) return;
        const enabledViews = viewsCsv
            .split(',')
            .map((v) => v.trim())
            .filter(Boolean);
        const res = await fetch('/admin/governance-bundles', {
            method: 'POST',
            headers: buildJsonHeaders(),
            body: JSON.stringify({
                name: name.trim(),
                description: description.trim() || null,
                bundle_config: {
                    enabled_views: enabledViews,
                    default_assignee: defaultAssignee,
                },
            }),
        });
        if (!res.ok) {
            toast.error(t('errors.serverErrorTitle'));
            return;
        }
        setCreateOpen(false);
        setName('');
        setDescription('');
        router.reload();
    };

    const openBind = (bundle: GovernanceBundleDto) => {
        setBindTarget(bundle);
        setSelectedProjectIds(bundle.project_ids);
    };

    const handleBindSubmit = async () => {
        if (!bindTarget) return;
        const res = await fetch(`/admin/governance-bundles/${bindTarget.id}/projects`, {
            method: 'POST',
            headers: buildJsonHeaders(),
            body: JSON.stringify({ project_ids: selectedProjectIds }),
        });
        if (res.ok) {
            setBundles((prev) =>
                prev.map((b) =>
                    b.id === bindTarget.id
                        ? { ...b, project_ids: selectedProjectIds, bound_projects_count: selectedProjectIds.length }
                        : b,
                ),
            );
            setBindTarget(null);
        }
    };

    const handlePreview = async (bundle: GovernanceBundleDto) => {
        setBusyId(bundle.id);
        try {
            const res = await fetch(`/admin/governance-bundles/${bundle.id}/preview`, {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify({}),
            });
            if (res.ok) {
                const data = (await res.json()) as { run: SyncRunDto; impact_report: PreviewReport };
                setPreviewReport(data.impact_report);
                setSyncRuns((prev) => [data.run, ...prev]);
            }
        } finally {
            setBusyId(null);
        }
    };

    const handleSync = async (bundle: GovernanceBundleDto) => {
        setBusyId(bundle.id);
        try {
            const res = await fetch(`/admin/governance-bundles/${bundle.id}/sync`, {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify({}),
            });
            if (res.ok) {
                const data = (await res.json()) as { run: SyncRunDto };
                setSyncRuns((prev) => [data.run, ...prev]);
                toast.success(t('governanceBundles.syncedToast', { count: data.run.affected_projects_count }));
            }
        } finally {
            setBusyId(null);
        }
    };

    const handleRollback = async (run: SyncRunDto) => {
        setBusyId(run.id);
        try {
            const res = await fetch(`/admin/governance-bundles/${run.bundle_id}/rollback/${run.id}`, {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify({}),
            });
            if (res.ok) {
                const data = (await res.json()) as { run: SyncRunDto; restored_projects_count: number };
                setSyncRuns((prev) => prev.map((r) => (r.id === run.id ? data.run : r)));
                toast.success(t('governanceBundles.rolledBackToast', { count: data.restored_projects_count }));
            }
        } finally {
            setBusyId(null);
        }
    };

    return (
        <OrgAdminLayout maxWidth="max-w-5xl">
            <Head title={`${organization.name} · ${t('governanceBundles.title')}`} />
            <div className="space-y-6">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div>
                        <h1 className="flex items-center gap-2 text-2xl font-bold tracking-tight">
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
                        {bundles.map((bundle) => (
                            <Card key={bundle.id}>
                                <CardHeader className="space-y-1.5">
                                    <div className="flex items-center justify-between gap-2">
                                        <CardTitle className="text-base">{bundle.name}</CardTitle>
                                        <Badge variant="outline">
                                            {t('governanceBundles.versionBadge', { version: bundle.version })}
                                        </Badge>
                                    </div>
                                    {bundle.description && <CardDescription>{bundle.description}</CardDescription>}
                                </CardHeader>
                                <CardContent className="space-y-3">
                                    <p className="text-xs text-[var(--text-muted)]">
                                        {t('governanceBundles.boundProjects', { count: bundle.bound_projects_count })}
                                    </p>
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
                        ))}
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
                                            onClick={() => void handleRollback(run)}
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
                <DialogContent className="max-w-md">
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
                        <div className="space-y-1">
                            <Label>{t('governanceBundles.viewsLabel')}</Label>
                            <Input value={viewsCsv} onChange={(e) => setViewsCsv(e.target.value)} />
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
                                    <SelectItem value="unassigned">Unassigned</SelectItem>
                                    <SelectItem value="project_lead">Project Lead</SelectItem>
                                </SelectContent>
                            </Select>
                        </div>
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setCreateOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit">{t('common.create')}</Button>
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
                        {projects.map((p) => {
                            const checked = selectedProjectIds.includes(p.id);
                            return (
                                <label key={p.id} className="flex items-center gap-2.5 text-sm cursor-pointer">
                                    <Checkbox
                                        checked={checked}
                                        onCheckedChange={(c) => {
                                            setSelectedProjectIds((prev) =>
                                                c === true ? [...prev, p.id] : prev.filter((id) => id !== p.id),
                                            );
                                        }}
                                    />
                                    <span className="font-mono text-xs text-[var(--text-muted)]">{p.key}</span>
                                    <span>{p.name}</span>
                                </label>
                            );
                        })}
                    </div>
                    <div className="flex justify-end gap-2">
                        <Button type="button" variant="ghost" onClick={() => setBindTarget(null)}>
                            {t('common.cancel')}
                        </Button>
                        <Button type="button" onClick={() => void handleBindSubmit()}>
                            {t('common.save')}
                        </Button>
                    </div>
                </DialogContent>
            </Dialog>

            <Dialog open={previewReport !== null} onOpenChange={(o) => !o && setPreviewReport(null)}>
                <DialogContent className="max-w-lg">
                    <DialogHeader>
                        <DialogTitle>{t('governanceBundles.previewTitle')}</DialogTitle>
                    </DialogHeader>
                    {previewReport && (
                        <div className="space-y-3 text-xs">
                            <p className="font-medium">
                                {t('governanceBundles.affectedProjects', {
                                    count: previewReport.affected_projects_count,
                                })}
                            </p>
                            <div className="max-h-72 space-y-2 overflow-y-auto">
                                {previewReport.projects.map((p) => (
                                    <div
                                        key={p.project_id}
                                        className="rounded-md border border-[var(--border-subtle)] p-2.5"
                                    >
                                        <p className="font-semibold">
                                            {p.project_key} · {p.project_name}
                                        </p>
                                        {p.changes.length === 0 ? (
                                            <p className="text-[var(--text-muted)]">No changes</p>
                                        ) : (
                                            <ul className="mt-1 space-y-0.5 font-mono text-[11px]">
                                                {p.changes.map((c, i) => (
                                                    <li key={i}>
                                                        {c.field}: {JSON.stringify(c.before)} →{' '}
                                                        {JSON.stringify(c.after)}
                                                    </li>
                                                ))}
                                            </ul>
                                        )}
                                    </div>
                                ))}
                            </div>
                        </div>
                    )}
                </DialogContent>
            </Dialog>
        </OrgAdminLayout>
    );
}
