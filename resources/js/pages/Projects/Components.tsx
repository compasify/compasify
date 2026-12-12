import { Head, router, useForm } from '@inertiajs/react';
import { Plus, Trash2 } from 'lucide-react';
import { useState } from 'react';
import { EmptyState } from '@/components/empty/EmptyState';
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
import { Card } from '@/components/ui/card';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { UserSummary } from '@/types/auth';
import type { ComponentDto } from '@/types/issue';
import type { Project } from '@/types/org';

export default function ProjectComponents({
    project,
    components,
    users,
    canAdminister,
}: {
    project: Project;
    components: ComponentDto[];
    users: UserSummary[];
    canAdminister: boolean;
}) {
    const { t } = useTranslation();
    const [open, setOpen] = useState(false);
    const [deleteId, setDeleteId] = useState<number | null>(null);

    const form = useForm({
        name: '',
        description: '',
        lead_id: 'none',
        default_assignee_type: 'component_lead',
    });

    const submitCreate = (e: React.FormEvent) => {
        e.preventDefault();
        form.transform((data) => ({
            ...data,
            lead_id: data.lead_id === 'none' ? null : Number(data.lead_id),
        }));
        form.post(`/projects/${project.id}/components`, {
            onSuccess: () => {
                form.reset();
                setOpen(false);
            },
        });
    };

    const confirmDeleteComponent = () => {
        if (deleteId === null) return;
        router.delete(`/projects/${project.id}/components/${deleteId}`, {
            preserveScroll: true,
            onFinish: () => setDeleteId(null),
        });
    };

    return (
        <ProjectLayout project={project} tabs>
            <Head title={`${project.key} · ${t('agile.components.title')}`} />
            <div className="space-y-5">
                <div className="flex items-center justify-between gap-3">
                    <div>
                        <h1 className="text-2xl font-bold tracking-tight" data-testid="components-title">
                            {t('agile.components.title')}
                        </h1>
                        <p className="text-sm text-[var(--text-muted)]">
                            {project.name} ({project.key})
                        </p>
                    </div>
                    {canAdminister && (
                        <Button
                            type="button"
                            size="sm"
                            onClick={() => setOpen(true)}
                            data-testid="create-component-btn"
                        >
                            <Plus className="h-4 w-4" />
                            <span>{t('agile.components.createComponent')}</span>
                        </Button>
                    )}
                </div>

                {components.length === 0 ? (
                    <EmptyState
                        variant="generic"
                        title={t('agile.components.noComponents')}
                        description={t('agile.components.title')}
                        actionLabel={canAdminister ? t('agile.components.createComponent') : undefined}
                        onAction={canAdminister ? () => setOpen(true) : undefined}
                    />
                ) : (
                    <Card className="overflow-hidden">
                        <div className="overflow-x-auto">
                            <table className="w-full text-left text-sm">
                                <thead className="border-b border-[var(--border-default)] bg-[var(--bg-surface)] text-xs font-semibold uppercase text-[var(--text-muted)]">
                                    <tr>
                                        <th className="px-4 py-2.5">{t('agile.components.componentName')}</th>
                                        <th className="px-4 py-2.5">{t('agile.components.componentLead')}</th>
                                        <th className="px-4 py-2.5">{t('agile.components.defaultAssignee')}</th>
                                        <th className="px-4 py-2.5">{t('agile.components.issuesCount')}</th>
                                        <th className="px-4 py-2.5 text-right">{t('common.actions')}</th>
                                    </tr>
                                </thead>
                                <tbody className="divide-y divide-[var(--border-subtle)]">
                                    {components.map((c) => (
                                        <tr key={c.id} className="hover:bg-[var(--bg-surface)]">
                                            <td className="px-4 py-3">
                                                <p className="font-semibold text-[var(--text-primary)]">{c.name}</p>
                                                {c.description && (
                                                    <p className="text-xs text-[var(--text-muted)]">{c.description}</p>
                                                )}
                                            </td>
                                            <td className="px-4 py-3 text-xs">{c.lead?.name ?? '—'}</td>
                                            <td className="px-4 py-3">
                                                <Badge variant="outline" className="text-[10px]">
                                                    {c.default_assignee_type === 'component_lead'
                                                        ? t('agile.components.leadAutoAssign')
                                                        : c.default_assignee_type === 'unassigned'
                                                          ? t('agile.components.unassigned')
                                                          : t('agile.components.projectDefault')}
                                                </Badge>
                                            </td>
                                            <td className="px-4 py-3 text-xs font-mono">{c.issue_count ?? 0}</td>
                                            <td className="px-4 py-3 text-right">
                                                {canAdminister && (
                                                    <Button
                                                        type="button"
                                                        size="icon"
                                                        variant="ghost"
                                                        aria-label={t('common.delete')}
                                                        onClick={() => setDeleteId(c.id)}
                                                        className="h-7 w-7 text-[var(--danger-fg)]"
                                                    >
                                                        <Trash2 className="h-3.5 w-3.5" />
                                                    </Button>
                                                )}
                                            </td>
                                        </tr>
                                    ))}
                                </tbody>
                            </table>
                        </div>
                    </Card>
                )}
            </div>

            <Dialog open={open} onOpenChange={setOpen}>
                <DialogContent className="max-w-md" data-testid="create-component-modal">
                    <DialogHeader>
                        <DialogTitle>{t('agile.components.createComponent')}</DialogTitle>
                    </DialogHeader>
                    <form onSubmit={submitCreate} className="space-y-4">
                        <div className="space-y-1">
                            <Label>{t('agile.components.componentName')}</Label>
                            <Input
                                value={form.data.name}
                                onChange={(e) => form.setData('name', e.target.value)}
                                placeholder={t('ui.componentNameExample')}
                                required
                                data-testid="component-name-input"
                            />
                        </div>
                        <div className="space-y-1">
                            <Label>{t('agile.components.componentLead')}</Label>
                            <Select value={form.data.lead_id} onValueChange={(v) => form.setData('lead_id', v)}>
                                <SelectTrigger>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="none">{t('common.none')}</SelectItem>
                                    {users.map((u) => (
                                        <SelectItem key={u.id} value={String(u.id)}>
                                            {u.name}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </div>
                        <div className="space-y-1">
                            <Label>{t('agile.components.defaultAssignee')}</Label>
                            <Select
                                value={form.data.default_assignee_type}
                                onValueChange={(v) => form.setData('default_assignee_type', v)}
                            >
                                <SelectTrigger>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="component_lead">
                                        {t('agile.components.leadAutoAssign')}
                                    </SelectItem>
                                    <SelectItem value="project_default">
                                        {t('agile.components.projectDefault')}
                                    </SelectItem>
                                    <SelectItem value="unassigned">{t('agile.components.unassigned')}</SelectItem>
                                </SelectContent>
                            </Select>
                        </div>
                        <div className="space-y-1">
                            <Label>{t('common.description')}</Label>
                            <Textarea
                                value={form.data.description}
                                onChange={(e) => form.setData('description', e.target.value)}
                                rows={2}
                            />
                        </div>
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={form.processing} data-testid="component-submit-btn">
                                {t('common.create')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            <AlertDialog open={deleteId !== null} onOpenChange={(o) => !o && setDeleteId(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('ui.componentsDeleteTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>{t('ui.componentsDeleteDesc')}</AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction onClick={confirmDeleteComponent}>{t('common.delete')}</AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </ProjectLayout>
    );
}
