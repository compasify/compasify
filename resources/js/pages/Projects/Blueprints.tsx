import { Head, router, usePage } from '@inertiajs/react';
import { Layers, Pencil, Plus, Rocket, Trash2, X } from 'lucide-react';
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
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import { apiRequest } from '@/lib/http';
import type { SharedPageProps, UserSummary } from '@/types/auth';
import type { Organization } from '@/types/org';

interface StagedTask {
    ref_id: string;
    summary: string;
    offset_days: number;
    duration_days?: number;
    role_placeholder?: string;
}

interface EditableTaskRow {
    ref_id: string;
    summary: string;
    offset_days: string;
    duration_days: string;
    role_placeholder: string;
}

interface BlueprintDto {
    id: number;
    name: string;
    description: string | null;
    template: 'scrum' | 'kanban';
    status: 'draft' | 'published';
    staging_data: {
        tasks?: StagedTask[];
        roles?: string[];
    };
}

function emptyTaskRow(index: number): EditableTaskRow {
    return {
        ref_id: `t${index + 1}`,
        summary: '',
        offset_days: '0',
        duration_days: '2',
        role_placeholder: '',
    };
}

function toTaskRows(tasks?: StagedTask[]): EditableTaskRow[] {
    if (!tasks || tasks.length === 0) {
        return [emptyTaskRow(0)];
    }
    return tasks.map((t, idx) => ({
        ref_id: t.ref_id || `t${idx + 1}`,
        summary: t.summary,
        offset_days: String(t.offset_days ?? 0),
        duration_days: String(t.duration_days ?? 2),
        role_placeholder: t.role_placeholder ?? '',
    }));
}

function serializeTaskRows(rows: EditableTaskRow[]): { tasks: StagedTask[]; roles: string[]; links: unknown[] } {
    const rolesSet = new Set<string>();
    const tasks: StagedTask[] = [];
    rows.forEach((row, idx) => {
        const summary = row.summary.trim();
        if (!summary) return;
        const role = row.role_placeholder.trim() || undefined;
        if (role) rolesSet.add(role);
        tasks.push({
            ref_id: row.ref_id || `t${idx + 1}`,
            summary,
            offset_days: Number.parseInt(row.offset_days || '0', 10) || 0,
            duration_days: Math.max(0, Number.parseInt(row.duration_days || '2', 10) || 0),
            role_placeholder: role,
        });
    });
    return { tasks, roles: Array.from(rolesSet), links: [] };
}

export default function ProjectBlueprints({
    organization,
    blueprints: initialBlueprints,
    users,
}: {
    organization: Organization;
    blueprints: BlueprintDto[];
    users: UserSummary[];
}) {
    const { t } = useTranslation();
    const { navProjects, canCreateProject } = usePage<SharedPageProps>().props;

    const [blueprints, setBlueprints] = useState<BlueprintDto[]>(initialBlueprints);
    useEffect(() => {
        setBlueprints(initialBlueprints);
    }, [initialBlueprints]);

    const [formOpen, setFormOpen] = useState(false);
    const [editingBp, setEditingBp] = useState<BlueprintDto | null>(null);
    const [name, setName] = useState('');
    const [description, setDescription] = useState('');
    const [template, setTemplate] = useState<'scrum' | 'kanban'>('scrum');
    const [status, setStatus] = useState<'draft' | 'published'>('draft');
    const [taskRows, setTaskRows] = useState<EditableTaskRow[]>([emptyTaskRow(0)]);
    const [submitting, setSubmitting] = useState(false);

    const [deleteTarget, setDeleteTarget] = useState<BlueprintDto | null>(null);
    const [deleting, setDeleting] = useState(false);
    const [togglingId, setTogglingId] = useState<number | null>(null);

    const [launchTarget, setLaunchTarget] = useState<BlueprintDto | null>(null);
    const [launchMode, setLaunchMode] = useState<'new' | 'existing'>(canCreateProject ? 'new' : 'existing');
    const [targetProjectId, setTargetProjectId] = useState<string>(navProjects[0] ? String(navProjects[0].id) : '');
    const [launchKey, setLaunchKey] = useState('');
    const [launchName, setLaunchName] = useState('');
    const [launchDate, setLaunchDate] = useState(() => new Date().toISOString().slice(0, 10));
    const [roleMappings, setRoleMappings] = useState<Record<string, string>>({});
    const [launching, setLaunching] = useState(false);

    const openCreateDialog = () => {
        setEditingBp(null);
        setName('');
        setDescription('');
        setTemplate('scrum');
        setStatus('draft');
        setTaskRows([emptyTaskRow(0)]);
        setFormOpen(true);
    };

    const openEditDialog = (bp: BlueprintDto) => {
        setEditingBp(bp);
        setName(bp.name);
        setDescription(bp.description ?? '');
        setTemplate(bp.template);
        setStatus(bp.status);
        setTaskRows(toTaskRows(bp.staging_data?.tasks));
        setFormOpen(true);
    };

    const updateTaskRow = (idx: number, patch: Partial<EditableTaskRow>) => {
        setTaskRows((prev) => prev.map((r, i) => (i === idx ? { ...r, ...patch } : r)));
    };

    const addTaskRow = () => {
        setTaskRows((prev) => [...prev, emptyTaskRow(prev.length)]);
    };

    const removeTaskRow = (idx: number) => {
        setTaskRows((prev) => (prev.length <= 1 ? [emptyTaskRow(0)] : prev.filter((_, i) => i !== idx)));
    };

    const handleSaveBlueprint = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!name.trim()) return;
        setSubmitting(true);
        try {
            const staging_data = serializeTaskRows(taskRows);
            if (editingBp) {
                const res = await apiRequest<{ blueprint: BlueprintDto }>(`/blueprints/${editingBp.id}`, {
                    method: 'PATCH',
                    body: {
                        name: name.trim(),
                        description: description.trim() || null,
                        template,
                        status,
                        staging_data,
                    },
                    fallbackError: t('errors.serverErrorTitle'),
                });
                if (!res.ok || !res.data?.blueprint) {
                    toast.error(res.error ?? t('errors.serverErrorTitle'));
                    return;
                }
                setBlueprints((prev) => prev.map((b) => (b.id === editingBp.id ? res.data!.blueprint : b)));
                setFormOpen(false);
                toast.success(t('blueprints.updatedToast'));
                router.reload({ only: ['blueprints'] });
            } else {
                const res = await apiRequest<{ blueprint: BlueprintDto }>('/blueprints', {
                    method: 'POST',
                    body: {
                        name: name.trim(),
                        description: description.trim() || null,
                        template,
                        status,
                        staging_data,
                    },
                    fallbackError: t('errors.serverErrorTitle'),
                });
                if (!res.ok || !res.data?.blueprint) {
                    toast.error(res.error ?? t('errors.serverErrorTitle'));
                    return;
                }
                setBlueprints((prev) => [res.data!.blueprint, ...prev]);
                setFormOpen(false);
                toast.success(t('blueprints.createdToast'));
                router.reload({ only: ['blueprints'] });
            }
        } finally {
            setSubmitting(false);
        }
    };

    const handleToggleStatus = async (bp: BlueprintDto) => {
        const nextStatus = bp.status === 'published' ? 'draft' : 'published';
        setTogglingId(bp.id);
        try {
            const res = await apiRequest<{ blueprint: BlueprintDto }>(`/blueprints/${bp.id}`, {
                method: 'PATCH',
                body: { status: nextStatus },
                fallbackError: t('errors.serverErrorTitle'),
            });
            if (!res.ok || !res.data?.blueprint) {
                toast.error(res.error ?? t('errors.serverErrorTitle'));
                return;
            }
            setBlueprints((prev) => prev.map((b) => (b.id === bp.id ? res.data!.blueprint : b)));
            toast.success(t('blueprints.updatedToast'));
            router.reload({ only: ['blueprints'] });
        } finally {
            setTogglingId(null);
        }
    };

    const handleDelete = async () => {
        if (!deleteTarget) return;
        setDeleting(true);
        try {
            const res = await apiRequest(`/blueprints/${deleteTarget.id}`, {
                method: 'DELETE',
                fallbackError: t('errors.serverErrorTitle'),
            });
            if (!res.ok) {
                toast.error(res.error ?? t('errors.serverErrorTitle'));
                return;
            }
            setBlueprints((prev) => prev.filter((b) => b.id !== deleteTarget.id));
            setDeleteTarget(null);
            toast.success(t('blueprints.deletedToast'));
            router.reload({ only: ['blueprints'] });
        } finally {
            setDeleting(false);
        }
    };

    const openLaunch = (bp: BlueprintDto) => {
        setLaunchTarget(bp);
        setLaunchMode(canCreateProject ? 'new' : 'existing');
        if (!targetProjectId && navProjects[0]) {
            setTargetProjectId(String(navProjects[0].id));
        }
        setLaunchName(bp.name);
        setLaunchKey(
            bp.name
                .replace(/[^a-zA-Z0-9]/g, '')
                .slice(0, 4)
                .toUpperCase() || 'BP',
        );
        setRoleMappings({});
    };

    const handleLaunch = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!launchTarget) return;
        setLaunching(true);
        try {
            const numericRoles: Record<string, number> = {};
            for (const [role, uid] of Object.entries(roleMappings)) {
                if (uid && uid !== 'none') numericRoles[role] = Number(uid);
            }
            const body =
                launchMode === 'existing'
                    ? {
                          target_project_id: Number(targetProjectId),
                          launch_date: launchDate,
                          role_mappings: numericRoles,
                      }
                    : {
                          key: launchKey.trim().toUpperCase(),
                          name: launchName.trim(),
                          launch_date: launchDate,
                          role_mappings: numericRoles,
                      };

            const res = await apiRequest<{
                project: { id: number; key: string };
                created_issues_count: number;
            }>(`/blueprints/${launchTarget.id}/launch`, {
                method: 'POST',
                body,
                fallbackError: t('errors.serverErrorTitle'),
            });
            if (!res.ok || !res.data?.project) {
                toast.error(res.error ?? t('errors.serverErrorTitle'));
                return;
            }
            toast.success(
                t('blueprints.launchedToast', {
                    key: res.data.project.key,
                    count: res.data.created_issues_count,
                }),
            );
            setLaunchTarget(null);
            router.visit(`/projects/${res.data.project.id}/board`);
        } finally {
            setLaunching(false);
        }
    };

    const rolesForLaunch = launchTarget
        ? Array.from(
              new Set([
                  ...(launchTarget.staging_data?.roles ?? []),
                  ...(launchTarget.staging_data?.tasks ?? [])
                      .map((task) => task.role_placeholder)
                      .filter((r): r is string => Boolean(r)),
              ]),
          )
        : [];

    return (
        <AppShell>
            <Head title={`${organization.name} · ${t('blueprints.title')}`} />
            <div className="space-y-6">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div>
                        <h1 className="flex items-center gap-2 text-2xl font-bold tracking-tight text-[var(--text-primary)]">
                            <Layers className="h-5 w-5 text-[var(--accent-fg)]" />
                            <span>{t('blueprints.title')}</span>
                        </h1>
                        <p className="text-sm text-[var(--text-muted)]">{t('blueprints.subtitle')}</p>
                    </div>
                    {canCreateProject && (
                        <Button type="button" size="sm" onClick={openCreateDialog} data-testid="create-blueprint-btn">
                            <Plus className="h-4 w-4" />
                            <span>{t('blueprints.createButton')}</span>
                        </Button>
                    )}
                </div>

                {blueprints.length === 0 ? (
                    <Card>
                        <CardContent className="py-10 text-center text-sm text-[var(--text-muted)]">
                            {t('blueprints.empty')}
                        </CardContent>
                    </Card>
                ) : (
                    <div className="grid gap-4 md:grid-cols-2 lg:grid-cols-3">
                        {blueprints.map((bp) => {
                            const taskCount = bp.staging_data?.tasks?.length ?? 0;
                            return (
                                <Card key={bp.id} className="flex flex-col justify-between">
                                    <CardHeader className="space-y-2">
                                        <div className="flex items-start justify-between gap-2">
                                            <CardTitle className="text-base text-[var(--text-primary)]">
                                                {bp.name}
                                            </CardTitle>
                                            <Badge variant={bp.status === 'published' ? 'success' : 'outline'}>
                                                {bp.status === 'published'
                                                    ? t('blueprints.statusPublished')
                                                    : t('blueprints.statusDraft')}
                                            </Badge>
                                        </div>
                                        {bp.description && <CardDescription>{bp.description}</CardDescription>}
                                    </CardHeader>
                                    <CardContent className="space-y-4">
                                        <div className="flex items-center gap-2 text-xs text-[var(--text-muted)]">
                                            <Badge variant="default">{bp.template}</Badge>
                                            <span>{t('blueprints.tasksCount', { count: taskCount })}</span>
                                        </div>
                                        <div className="flex flex-wrap items-center justify-between gap-2">
                                            <div className="flex flex-wrap items-center gap-1.5">
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    onClick={() => openLaunch(bp)}
                                                    data-testid={`launch-blueprint-${bp.id}`}
                                                >
                                                    <Rocket className="h-3.5 w-3.5" />
                                                    <span>{t('blueprints.launchButton')}</span>
                                                </Button>
                                                {canCreateProject && (
                                                    <Button
                                                        type="button"
                                                        size="sm"
                                                        variant="outline"
                                                        disabled={togglingId === bp.id}
                                                        onClick={() => void handleToggleStatus(bp)}
                                                    >
                                                        {bp.status === 'published'
                                                            ? t('blueprints.unpublishButton')
                                                            : t('blueprints.publishButton')}
                                                    </Button>
                                                )}
                                            </div>
                                            {canCreateProject && (
                                                <div className="flex items-center gap-1">
                                                    <Button
                                                        type="button"
                                                        size="icon"
                                                        variant="ghost"
                                                        aria-label={t('blueprints.editButton')}
                                                        onClick={() => openEditDialog(bp)}
                                                        className="h-8 w-8"
                                                    >
                                                        <Pencil className="h-4 w-4" />
                                                    </Button>
                                                    <Button
                                                        type="button"
                                                        size="icon"
                                                        variant="ghost"
                                                        aria-label={t('common.delete')}
                                                        onClick={() => setDeleteTarget(bp)}
                                                        className="h-8 w-8 text-[var(--danger-fg)]"
                                                    >
                                                        <Trash2 className="h-4 w-4" />
                                                    </Button>
                                                </div>
                                            )}
                                        </div>
                                    </CardContent>
                                </Card>
                            );
                        })}
                    </div>
                )}
            </div>

            {/* Create / Edit Blueprint Dialog */}
            <Dialog open={formOpen} onOpenChange={setFormOpen}>
                <DialogContent className="max-w-2xl max-h-[85vh] overflow-y-auto">
                    <DialogHeader>
                        <DialogTitle>{editingBp ? t('blueprints.editTitle') : t('blueprints.createTitle')}</DialogTitle>
                    </DialogHeader>
                    <form onSubmit={(e) => void handleSaveBlueprint(e)} className="space-y-4">
                        <div className="grid gap-3 sm:grid-cols-2">
                            <div className="space-y-1">
                                <Label>{t('blueprints.nameLabel')}</Label>
                                <Input value={name} onChange={(e) => setName(e.target.value)} required />
                            </div>
                            <div className="space-y-1">
                                <Label>{t('blueprints.descriptionLabel')}</Label>
                                <Input value={description} onChange={(e) => setDescription(e.target.value)} />
                            </div>
                        </div>

                        <div className="grid gap-3 sm:grid-cols-2">
                            <div className="space-y-1">
                                <Label>{t('projects.templateLabel')}</Label>
                                <Select value={template} onValueChange={(v) => setTemplate(v as 'scrum' | 'kanban')}>
                                    <SelectTrigger>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="scrum">{t('projects.scrum')}</SelectItem>
                                        <SelectItem value="kanban">{t('projects.kanban')}</SelectItem>
                                    </SelectContent>
                                </Select>
                            </div>
                            <div className="space-y-1">
                                <Label>{t('crmHub.statusLabel')}</Label>
                                <Select value={status} onValueChange={(v) => setStatus(v as 'draft' | 'published')}>
                                    <SelectTrigger>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="draft">{t('blueprints.statusDraft')}</SelectItem>
                                        <SelectItem value="published">{t('blueprints.statusPublished')}</SelectItem>
                                    </SelectContent>
                                </Select>
                            </div>
                        </div>

                        <div className="space-y-2">
                            <div className="flex items-center justify-between">
                                <Label>
                                    {t('blueprints.tasksCount', {
                                        count: taskRows.filter((r) => r.summary.trim()).length,
                                    })}
                                </Label>
                                <Button type="button" size="sm" variant="outline" onClick={addTaskRow}>
                                    <Plus className="h-3.5 w-3.5" />
                                    <span>{t('blueprints.addTaskRow')}</span>
                                </Button>
                            </div>
                            <div className="space-y-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)] p-2.5">
                                {taskRows.map((row, idx) => (
                                    <div
                                        key={row.ref_id + '-' + idx}
                                        className="grid gap-2 sm:grid-cols-12 items-center"
                                    >
                                        <Input
                                            className="sm:col-span-5"
                                            value={row.summary}
                                            onChange={(e) => updateTaskRow(idx, { summary: e.target.value })}
                                            placeholder={t('blueprints.taskSummaryPlaceholder')}
                                        />
                                        <Input
                                            type="number"
                                            className="sm:col-span-2"
                                            value={row.offset_days}
                                            onChange={(e) => updateTaskRow(idx, { offset_days: e.target.value })}
                                            placeholder={t('blueprints.offsetDaysLabel')}
                                            aria-label={t('blueprints.offsetDaysLabel')}
                                        />
                                        <Input
                                            type="number"
                                            min={0}
                                            className="sm:col-span-2"
                                            value={row.duration_days}
                                            onChange={(e) => updateTaskRow(idx, { duration_days: e.target.value })}
                                            placeholder={t('blueprints.durationDaysLabel')}
                                            aria-label={t('blueprints.durationDaysLabel')}
                                        />
                                        <Input
                                            className="sm:col-span-2"
                                            value={row.role_placeholder}
                                            onChange={(e) => updateTaskRow(idx, { role_placeholder: e.target.value })}
                                            placeholder={t('blueprints.rolePlaceholderLabel')}
                                            aria-label={t('blueprints.rolePlaceholderLabel')}
                                        />
                                        <Button
                                            type="button"
                                            size="icon"
                                            variant="ghost"
                                            aria-label={t('common.remove')}
                                            onClick={() => removeTaskRow(idx)}
                                            className="sm:col-span-1 h-8 w-8 text-[var(--text-muted)]"
                                        >
                                            <X className="h-3.5 w-3.5" />
                                        </Button>
                                    </div>
                                ))}
                            </div>
                        </div>

                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setFormOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={submitting || !name.trim()}>
                                {submitting ? t('common.saving') : editingBp ? t('common.save') : t('common.create')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            {/* Launch Blueprint Dialog */}
            <Dialog open={launchTarget !== null} onOpenChange={(o) => !o && setLaunchTarget(null)}>
                <DialogContent className="max-w-md">
                    <DialogHeader>
                        <DialogTitle>{t('blueprints.launchTitle')}</DialogTitle>
                    </DialogHeader>
                    <form onSubmit={(e) => void handleLaunch(e)} className="space-y-4">
                        <div className="space-y-1">
                            <Label>{t('blueprints.launchTargetMode')}</Label>
                            <Select value={launchMode} onValueChange={(v) => setLaunchMode(v as 'new' | 'existing')}>
                                <SelectTrigger>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    {canCreateProject && (
                                        <SelectItem value="new">{t('blueprints.launchNewProject')}</SelectItem>
                                    )}
                                    {navProjects.length > 0 && (
                                        <SelectItem value="existing">
                                            {t('blueprints.launchExistingProject')}
                                        </SelectItem>
                                    )}
                                </SelectContent>
                            </Select>
                        </div>

                        {launchMode === 'new' ? (
                            <>
                                <div className="grid gap-3 sm:grid-cols-2">
                                    <div className="space-y-1">
                                        <Label>{t('blueprints.projectKey')}</Label>
                                        <Input
                                            value={launchKey}
                                            onChange={(e) => setLaunchKey(e.target.value)}
                                            required
                                        />
                                    </div>
                                    <div className="space-y-1">
                                        <Label>{t('blueprints.launchDate')}</Label>
                                        <Input
                                            type="date"
                                            value={launchDate}
                                            onChange={(e) => setLaunchDate(e.target.value)}
                                            required
                                        />
                                    </div>
                                </div>
                                <div className="space-y-1">
                                    <Label>{t('blueprints.projectName')}</Label>
                                    <Input
                                        value={launchName}
                                        onChange={(e) => setLaunchName(e.target.value)}
                                        required
                                    />
                                </div>
                            </>
                        ) : (
                            <div className="grid gap-3 sm:grid-cols-2">
                                <div className="space-y-1">
                                    <Label>{t('blueprints.targetProjectLabel')}</Label>
                                    <Select value={targetProjectId} onValueChange={setTargetProjectId}>
                                        <SelectTrigger>
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            {navProjects.map((p) => (
                                                <SelectItem key={p.id} value={String(p.id)}>
                                                    {p.key} · {p.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>
                                <div className="space-y-1">
                                    <Label>{t('blueprints.launchDate')}</Label>
                                    <Input
                                        type="date"
                                        value={launchDate}
                                        onChange={(e) => setLaunchDate(e.target.value)}
                                        required
                                    />
                                </div>
                            </div>
                        )}

                        {rolesForLaunch.length > 0 && (
                            <div className="space-y-2">
                                <Label className="text-xs uppercase text-[var(--text-muted)]">
                                    {t('blueprints.roleMappingsTitle')}
                                </Label>
                                {rolesForLaunch.map((role) => (
                                    <div key={role} className="grid grid-cols-2 items-center gap-2">
                                        <span className="font-mono text-xs">{role}</span>
                                        <Select
                                            value={roleMappings[role] ?? 'none'}
                                            onValueChange={(v) => setRoleMappings((prev) => ({ ...prev, [role]: v }))}
                                        >
                                            <SelectTrigger className="h-8 text-xs">
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                <SelectItem value="none">{t('blueprints.unassignedRole')}</SelectItem>
                                                {users.map((u) => (
                                                    <SelectItem key={u.id} value={String(u.id)}>
                                                        {u.name}
                                                    </SelectItem>
                                                ))}
                                            </SelectContent>
                                        </Select>
                                    </div>
                                ))}
                            </div>
                        )}
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setLaunchTarget(null)}>
                                {t('common.cancel')}
                            </Button>
                            <Button
                                type="submit"
                                disabled={launching || (launchMode === 'existing' && !targetProjectId)}
                            >
                                <Rocket className="h-3.5 w-3.5" />
                                <span>{t('blueprints.launchButton')}</span>
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            {/* Delete Confirm AlertDialog */}
            <AlertDialog open={deleteTarget !== null} onOpenChange={(o) => !o && setDeleteTarget(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('blueprints.deleteConfirmTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>{t('blueprints.deleteConfirmDesc')}</AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel disabled={deleting}>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction disabled={deleting} onClick={() => void handleDelete()}>
                            {t('common.delete')}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </AppShell>
    );
}
