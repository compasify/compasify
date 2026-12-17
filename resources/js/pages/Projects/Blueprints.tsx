import { Head, router } from '@inertiajs/react';
import { Layers, Plus, Rocket, Trash2 } from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import { buildJsonHeaders } from '@/lib/http';
import type { UserSummary } from '@/types/auth';
import type { Organization } from '@/types/org';

interface StagedTask {
    ref_id: string;
    summary: string;
    offset_days: number;
    duration_days?: number;
    role_placeholder?: string;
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
    const [blueprints, setBlueprints] = useState<BlueprintDto[]>(initialBlueprints);
    const [createOpen, setCreateOpen] = useState(false);
    const [name, setName] = useState('');
    const [description, setDescription] = useState('');
    const [template, setTemplate] = useState<'scrum' | 'kanban'>('scrum');
    const [tasksText, setTasksText] = useState('');
    const [submitting, setSubmitting] = useState(false);

    const [launchTarget, setLaunchTarget] = useState<BlueprintDto | null>(null);
    const [launchKey, setLaunchKey] = useState('');
    const [launchName, setLaunchName] = useState('');
    const [launchDate, setLaunchDate] = useState(() => new Date().toISOString().slice(0, 10));
    const [roleMappings, setRoleMappings] = useState<Record<string, string>>({});
    const [launching, setLaunching] = useState(false);

    const handleCreate = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!name.trim()) return;
        setSubmitting(true);
        try {
            const lines = tasksText
                .split('\n')
                .map((l) => l.trim())
                .filter(Boolean);
            const rolesSet = new Set<string>();
            const tasks: StagedTask[] = lines.map((line, idx) => {
                const [summaryPart, offsetPart, durPart, rolePart] = line.split('|').map((s) => s.trim());
                const role = rolePart || undefined;
                if (role) rolesSet.add(role);
                return {
                    ref_id: `t${idx + 1}`,
                    summary: summaryPart || `Task ${idx + 1}`,
                    offset_days: Number.parseInt(offsetPart || '0', 10) || 0,
                    duration_days: Number.parseInt(durPart || '2', 10) || 2,
                    role_placeholder: role,
                };
            });
            const res = await fetch('/blueprints', {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify({
                    name: name.trim(),
                    description: description.trim() || null,
                    template,
                    status: 'draft',
                    staging_data: { tasks, roles: Array.from(rolesSet), links: [] },
                }),
            });
            if (!res.ok) {
                toast.error(t('errors.serverErrorTitle'));
                return;
            }
            const data = (await res.json()) as { blueprint: BlueprintDto };
            setBlueprints((prev) => [data.blueprint, ...prev]);
            setCreateOpen(false);
            setName('');
            setDescription('');
            setTasksText('');
            toast.success(t('blueprints.createdToast'));
        } finally {
            setSubmitting(false);
        }
    };

    const handleDelete = async (id: number) => {
        const res = await fetch(`/blueprints/${id}`, {
            method: 'DELETE',
            headers: buildJsonHeaders(),
        });
        if (res.ok) {
            setBlueprints((prev) => prev.filter((b) => b.id !== id));
        }
    };

    const openLaunch = (bp: BlueprintDto) => {
        setLaunchTarget(bp);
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
            const res = await fetch(`/blueprints/${launchTarget.id}/launch`, {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify({
                    key: launchKey.trim().toUpperCase(),
                    name: launchName.trim(),
                    launch_date: launchDate,
                    role_mappings: numericRoles,
                }),
            });
            if (!res.ok) {
                toast.error(t('errors.serverErrorTitle'));
                return;
            }
            const data = (await res.json()) as {
                project: { id: number; key: string };
                created_issues_count: number;
            };
            toast.success(
                t('blueprints.launchedToast', {
                    key: data.project.key,
                    count: data.created_issues_count,
                }),
            );
            setLaunchTarget(null);
            router.visit(`/projects/${data.project.id}/board`);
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
                        <h1 className="flex items-center gap-2 text-2xl font-bold tracking-tight">
                            <Layers className="h-5 w-5 text-[var(--accent-fg)]" />
                            <span>{t('blueprints.title')}</span>
                        </h1>
                        <p className="text-sm text-[var(--text-muted)]">{t('blueprints.subtitle')}</p>
                    </div>
                    <Button
                        type="button"
                        size="sm"
                        onClick={() => setCreateOpen(true)}
                        data-testid="create-blueprint-btn"
                    >
                        <Plus className="h-4 w-4" />
                        <span>{t('blueprints.createButton')}</span>
                    </Button>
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
                                            <CardTitle className="text-base">{bp.name}</CardTitle>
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
                                        <div className="flex items-center justify-between gap-2">
                                            <Button
                                                type="button"
                                                size="sm"
                                                onClick={() => openLaunch(bp)}
                                                data-testid={`launch-blueprint-${bp.id}`}
                                            >
                                                <Rocket className="h-3.5 w-3.5" />
                                                <span>{t('blueprints.launchButton')}</span>
                                            </Button>
                                            <Button
                                                type="button"
                                                size="icon"
                                                variant="ghost"
                                                aria-label={t('common.delete')}
                                                onClick={() => void handleDelete(bp.id)}
                                                className="h-8 w-8 text-[var(--danger-fg)]"
                                            >
                                                <Trash2 className="h-4 w-4" />
                                            </Button>
                                        </div>
                                    </CardContent>
                                </Card>
                            );
                        })}
                    </div>
                )}
            </div>

            <Dialog open={createOpen} onOpenChange={setCreateOpen}>
                <DialogContent className="max-w-lg">
                    <DialogHeader>
                        <DialogTitle>{t('blueprints.createTitle')}</DialogTitle>
                    </DialogHeader>
                    <form onSubmit={(e) => void handleCreate(e)} className="space-y-4">
                        <div className="space-y-1">
                            <Label>{t('blueprints.nameLabel')}</Label>
                            <Input value={name} onChange={(e) => setName(e.target.value)} required />
                        </div>
                        <div className="grid gap-3 sm:grid-cols-2">
                            <div className="space-y-1">
                                <Label>{t('projects.templateLabel')}</Label>
                                <Select value={template} onValueChange={(v) => setTemplate(v as 'scrum' | 'kanban')}>
                                    <SelectTrigger>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="scrum">Scrum</SelectItem>
                                        <SelectItem value="kanban">Kanban</SelectItem>
                                    </SelectContent>
                                </Select>
                            </div>
                            <div className="space-y-1">
                                <Label>{t('blueprints.descriptionLabel')}</Label>
                                <Input value={description} onChange={(e) => setDescription(e.target.value)} />
                            </div>
                        </div>
                        <div className="space-y-1">
                            <Label>{t('blueprints.tasksJsonLabel')}</Label>
                            <Textarea
                                rows={5}
                                value={tasksText}
                                onChange={(e) => setTasksText(e.target.value)}
                                placeholder={t('blueprints.tasksPlaceholder')}
                                className="font-mono text-xs"
                            />
                        </div>
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setCreateOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={submitting}>
                                {t('common.create')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            <Dialog open={launchTarget !== null} onOpenChange={(o) => !o && setLaunchTarget(null)}>
                <DialogContent className="max-w-md">
                    <DialogHeader>
                        <DialogTitle>{t('blueprints.launchTitle')}</DialogTitle>
                    </DialogHeader>
                    <form onSubmit={(e) => void handleLaunch(e)} className="space-y-4">
                        <div className="grid gap-3 sm:grid-cols-2">
                            <div className="space-y-1">
                                <Label>{t('blueprints.projectKey')}</Label>
                                <Input value={launchKey} onChange={(e) => setLaunchKey(e.target.value)} required />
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
                            <Input value={launchName} onChange={(e) => setLaunchName(e.target.value)} required />
                        </div>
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
                            <Button type="submit" disabled={launching}>
                                <Rocket className="h-3.5 w-3.5" />
                                <span>{t('blueprints.launchButton')}</span>
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>
        </AppShell>
    );
}
