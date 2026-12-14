import { Head, Link, router } from '@inertiajs/react';
import { ArrowLeft, Plus, Trash2 } from 'lucide-react';
import { useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { WorkflowDto, WorkflowSchemeDto } from '@/types/board';
import type { IssueTypeDto } from '@/types/issue';
import type { Project } from '@/types/org';

export default function WorkflowSchemesPage({
    project,
    schemes,
    workflows,
    issueTypes,
    canManage,
}: {
    project: Project | null;
    schemes: WorkflowSchemeDto[];
    workflows: Pick<WorkflowDto, 'id' | 'name' | 'is_default'>[];
    issueTypes: IssueTypeDto[];
    canManage: boolean;
}) {
    const { t } = useTranslation();
    const [open, setOpen] = useState(false);
    const [name, setName] = useState('');
    const [createError, setCreateError] = useState('');
    const [assignmentError, setAssignmentError] = useState('');
    const [defaultWfId, setDefaultWfId] = useState(String(workflows[0]?.id ?? ''));

    const submitCreate = (e: React.FormEvent) => {
        e.preventDefault();
        if (!name.trim() || !defaultWfId) return;
        setCreateError('');
        router.post(
            '/organizations/workflow-schemes',
            {
                name: name.trim(),
                entries: [{ issue_type_id: null, workflow_id: Number(defaultWfId) }],
            },
            {
                onError: (errors) => setCreateError(Object.values(errors).join(' ')),
                onSuccess: () => {
                    setName('');
                    setOpen(false);
                },
            },
        );
    };

    const updateEntry = (scheme: WorkflowSchemeDto, issueTypeId: number | null, workflowId: number) => {
        setAssignmentError('');
        const filtered = scheme.entries.filter((e) => e.issue_type_id !== issueTypeId);
        const nextEntries = [
            ...filtered.map((e) => ({ issue_type_id: e.issue_type_id, workflow_id: e.workflow_id })),
            { issue_type_id: issueTypeId, workflow_id: workflowId },
        ];
        router.patch(
            `/organizations/workflow-schemes/${scheme.id}`,
            { entries: nextEntries as never },
            { preserveScroll: true, onError: (errors) => setAssignmentError(Object.values(errors).join(' ')) },
        );
    };

    const content = (
        <div className="space-y-5">
            {assignmentError && (
                <p role="alert" className="text-sm text-rose-500">
                    {assignmentError}
                </p>
            )}
            <div className="flex flex-wrap items-center justify-between gap-3">
                <div>
                    <Link
                        href={
                            project ? `/organizations/workflows?project_id=${project.id}` : '/organizations/workflows'
                        }
                        className="inline-flex items-center gap-1 text-xs text-[var(--text-muted)] hover:underline"
                    >
                        <ArrowLeft className="h-3.5 w-3.5" />
                        <span>{t('agile.workflows.title')}</span>
                    </Link>
                    <h1 className="text-2xl font-bold tracking-tight" data-testid="workflow-schemes-title">
                        {t('agile.workflows.schemesTitle')}
                    </h1>
                </div>

                {canManage && (
                    <Button type="button" size="sm" onClick={() => setOpen(true)} data-testid="create-wf-scheme-btn">
                        <Plus className="h-4 w-4" />
                        <span>{t('agile.workflows.createScheme')}</span>
                    </Button>
                )}
            </div>

            <div className="space-y-4">
                {schemes.map((scheme) => {
                    const defaultEntry = scheme.entries.find((e) => e.issue_type_id === null);
                    return (
                        <Card key={scheme.id}>
                            <CardHeader className="flex flex-row items-center justify-between py-3 px-4 border-b border-[var(--border-default)]">
                                <div className="flex items-center gap-2">
                                    <CardTitle className="text-base">{scheme.name}</CardTitle>
                                    {scheme.is_default && <Badge variant="primary">{t('ui.defaultLabel')}</Badge>}
                                </div>
                                {canManage && !scheme.is_default && (
                                    <Button
                                        type="button"
                                        size="icon"
                                        variant="ghost"
                                        aria-label={t('common.delete')}
                                        title={t('common.delete')}
                                        onClick={() => router.delete(`/organizations/workflow-schemes/${scheme.id}`)}
                                        className="h-7 w-7 text-[var(--danger-fg)]"
                                    >
                                        <Trash2 className="h-3.5 w-3.5" />
                                    </Button>
                                )}
                            </CardHeader>
                            <CardContent className="p-4 space-y-3 text-xs">
                                <div className="grid gap-3 sm:grid-cols-2 items-center">
                                    <span className="font-semibold">{t('agile.workflows.defaultAllTypes')}</span>
                                    <Select
                                        disabled={!canManage}
                                        value={String(defaultEntry?.workflow_id ?? workflows[0]?.id ?? '')}
                                        onValueChange={(v) => updateEntry(scheme, null, Number(v))}
                                    >
                                        <SelectTrigger className="h-8 text-xs">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            {workflows.map((w) => (
                                                <SelectItem key={w.id} value={String(w.id)}>
                                                    {w.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>

                                {issueTypes.map((it) => {
                                    const entry = scheme.entries.find((e) => e.issue_type_id === it.id);
                                    const effectiveWfId =
                                        entry?.workflow_id ?? defaultEntry?.workflow_id ?? workflows[0]?.id;
                                    return (
                                        <div key={it.id} className="grid gap-3 sm:grid-cols-2 items-center">
                                            <span className="flex items-center gap-2">
                                                <span
                                                    className="h-2.5 w-2.5 rounded-sm"
                                                    style={{ backgroundColor: it.color }}
                                                />
                                                <span>{it.name}</span>
                                            </span>
                                            <Select
                                                disabled={!canManage}
                                                value={String(effectiveWfId ?? '')}
                                                onValueChange={(v) => updateEntry(scheme, it.id, Number(v))}
                                            >
                                                <SelectTrigger className="h-8 text-xs">
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    {workflows.map((w) => (
                                                        <SelectItem key={w.id} value={String(w.id)}>
                                                            {w.name}
                                                        </SelectItem>
                                                    ))}
                                                </SelectContent>
                                            </Select>
                                        </div>
                                    );
                                })}
                            </CardContent>
                        </Card>
                    );
                })}
            </div>

            <Dialog open={open} onOpenChange={setOpen}>
                <DialogContent className="max-w-sm">
                    <DialogHeader>
                        <DialogTitle>{t('agile.workflows.createScheme')}</DialogTitle>
                    </DialogHeader>
                    <form onSubmit={submitCreate} className="space-y-3">
                        {createError && (
                            <p role="alert" className="text-sm text-rose-500">
                                {createError}
                            </p>
                        )}
                        <div className="space-y-1">
                            <Label>{t('common.name')}</Label>
                            <Input value={name} onChange={(e) => setName(e.target.value)} required />
                        </div>
                        <div className="space-y-1">
                            <Label>{t('agile.workflows.defaultAllTypes')}</Label>
                            <Select value={defaultWfId} onValueChange={setDefaultWfId}>
                                <SelectTrigger>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    {workflows.map((w) => (
                                        <SelectItem key={w.id} value={String(w.id)}>
                                            {w.name}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </div>
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit">{t('common.create')}</Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>
        </div>
    );

    if (project) {
        return (
            <ProjectLayout project={project}>
                <Head title={`${project.key} · ${t('agile.workflows.schemesTitle')}`} />
                {content}
            </ProjectLayout>
        );
    }

    return (
        <AppShell>
            <Head title={t('agile.workflows.schemesTitle')} />
            {content}
        </AppShell>
    );
}
