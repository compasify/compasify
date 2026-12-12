import { Head, router } from '@inertiajs/react';
import { Plus } from 'lucide-react';
import { useState } from 'react';
import { EmptyState } from '@/components/empty/EmptyState';
import { DynamicTableLens } from '@/components/issues/DynamicTableLens';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { ProjectIssuesTablePageProps } from '@/types/views';

export default function ProjectIssues({
    project,
    issues,
    totalCount,
    hasMore,
    canCreate,
    canEdit,
    canAssign,
    canTransition,
    issueTypes,
    statuses,
    priorities,
    resolutions = [],
    users,
    teams,
    sprints,
    labels,
    epics,
    customFields,
    savedTableViews,
}: ProjectIssuesTablePageProps) {
    const { t } = useTranslation();
    const [open, setOpen] = useState(false);
    const [summary, setSummary] = useState('');
    const [issueTypeId, setIssueTypeId] = useState(
        String((issueTypes.find((it) => it.slug === 'task') ?? issueTypes[0])?.id ?? ''),
    );
    const [priorityId, setPriorityId] = useState(
        String((priorities.find((p) => p.is_default) ?? priorities[0])?.id ?? ''),
    );
    const [submitting, setSubmitting] = useState(false);

    const submitQuickIssue = (e: React.FormEvent) => {
        e.preventDefault();
        if (!summary.trim() || !issueTypeId) return;
        setSubmitting(true);
        router.post(
            `/projects/${project.id}/issues`,
            {
                issue_type_id: Number(issueTypeId),
                priority_id: priorityId ? Number(priorityId) : null,
                summary: summary.trim(),
            },
            {
                onSuccess: () => {
                    setSummary('');
                    setOpen(false);
                },
                onFinish: () => setSubmitting(false),
            },
        );
    };

    return (
        <ProjectLayout project={project} tabs wide activeTab="issues">
            <Head title={`${project.key} · ${t('projects.issuesListTitle')}`} />
            <div className="space-y-4">
                <div className="flex items-center justify-between gap-3">
                    <div>
                        <h1 className="text-2xl font-bold tracking-tight">{t('projects.issuesListTitle')}</h1>
                        <p className="text-sm text-[var(--text-muted)]">
                            {project.name} ({project.key}) · {t('views.table.title')}
                        </p>
                    </div>
                    {canCreate && (
                        <Button
                            type="button"
                            size="sm"
                            onClick={() => setOpen(true)}
                            data-testid="project-create-issue-btn"
                        >
                            <Plus className="h-4 w-4" />
                            <span>{t('projects.createIssue')}</span>
                        </Button>
                    )}
                </div>

                {totalCount === 0 && issues.length === 0 ? (
                    <EmptyState
                        variant="issues"
                        title={t('projects.noIssuesYet')}
                        description={t('empty.backlog.description')}
                        actionLabel={canCreate ? t('projects.createIssue') : undefined}
                        onAction={canCreate ? () => setOpen(true) : undefined}
                    />
                ) : (
                    <DynamicTableLens
                        project={project}
                        issues={issues}
                        totalCount={totalCount}
                        hasMore={hasMore}
                        canEdit={canEdit}
                        canAssign={canAssign}
                        canTransition={canTransition}
                        issueTypes={issueTypes}
                        statuses={statuses}
                        priorities={priorities}
                        resolutions={resolutions}
                        users={users}
                        teams={teams}
                        sprints={sprints}
                        labels={labels}
                        epics={epics}
                        customFields={customFields}
                        savedTableViews={savedTableViews}
                        onOpenCreate={canCreate ? () => setOpen(true) : undefined}
                    />
                )}
            </div>

            <Dialog open={open} onOpenChange={setOpen}>
                <DialogContent className="max-w-md">
                    <DialogHeader>
                        <DialogTitle>{t('projects.createIssue')}</DialogTitle>
                    </DialogHeader>
                    <form onSubmit={submitQuickIssue} className="space-y-3.5">
                        <div className="grid grid-cols-2 gap-3">
                            <div className="space-y-1">
                                <Label>{t('globalCreate.issueTypeLabel')}</Label>
                                <Select value={issueTypeId} onValueChange={setIssueTypeId}>
                                    <SelectTrigger>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {issueTypes
                                            .filter((it) => !it.is_subtask && it.hierarchy_level > 0)
                                            .map((it) => (
                                                <SelectItem key={it.id} value={String(it.id)}>
                                                    {it.name}
                                                </SelectItem>
                                            ))}
                                    </SelectContent>
                                </Select>
                            </div>
                            <div className="space-y-1">
                                <Label>{t('globalCreate.priorityLabel')}</Label>
                                <Select value={priorityId} onValueChange={setPriorityId}>
                                    <SelectTrigger>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {priorities.map((pr) => (
                                            <SelectItem key={pr.id} value={String(pr.id)}>
                                                {pr.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>
                        </div>

                        <div className="space-y-1">
                            <Label htmlFor="pi-summary">{t('globalCreate.summaryLabel')}</Label>
                            <Input
                                id="pi-summary"
                                value={summary}
                                onChange={(e) => setSummary(e.target.value)}
                                placeholder={t('globalCreate.summaryPlaceholder')}
                                required
                            />
                        </div>

                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={submitting}>
                                {submitting ? t('common.creating') : t('common.create')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>
        </ProjectLayout>
    );
}
