import { Head, Link, router } from '@inertiajs/react';
import { Plus } from 'lucide-react';
import { useState } from 'react';
import { EmptyState } from '@/components/empty/EmptyState';
import { IssueTypeIcon, PriorityIcon, StatusBadge } from '@/components/icons/JiraIcons';
import { Button } from '@/components/ui/button';
import { Card } from '@/components/ui/card';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { IssueSummaryDto, IssueTypeDto, PriorityDto } from '@/types/issue';
import type { Project } from '@/types/org';

export default function ProjectIssues({
    project,
    issues,
    canCreate,
    issueTypes,
    priorities,
}: {
    project: Project;
    issues: IssueSummaryDto[];
    canCreate: boolean;
    issueTypes: IssueTypeDto[];
    priorities: PriorityDto[];
}) {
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
        <ProjectLayout project={project} tabs>
            <Head title={`${project.key} · ${t('projects.issuesListTitle')}`} />
            <div className="space-y-5">
                <div className="flex items-center justify-between gap-3">
                    <div>
                        <h1 className="text-2xl font-bold tracking-tight">{t('projects.issuesListTitle')}</h1>
                        <p className="text-sm text-[var(--text-muted)]">
                            {project.name} ({project.key})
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

                {issues.length === 0 ? (
                    <EmptyState
                        variant="issues"
                        title={t('projects.noIssuesYet')}
                        description={t('empty.backlog.description')}
                        actionLabel={canCreate ? t('projects.createIssue') : undefined}
                        onAction={canCreate ? () => setOpen(true) : undefined}
                    />
                ) : (
                    <Card className="overflow-hidden">
                        <div className="max-h-[70vh] overflow-auto">
                            <table className="w-full text-left text-sm">
                                <thead className="sticky top-0 z-10 border-b border-[var(--border-default)] bg-[var(--bg-surface)] text-xs font-semibold uppercase text-[var(--text-muted)]">
                                    <tr>
                                        <th className="px-4 py-2.5">{t('m5Extra.colKey')}</th>
                                        <th className="px-4 py-2.5">{t('globalCreate.issueTypeLabel')}</th>
                                        <th className="px-4 py-2.5">{t('globalCreate.summaryLabel')}</th>
                                        <th className="px-4 py-2.5">{t('issues.status')}</th>
                                        <th className="px-4 py-2.5">{t('issues.priority')}</th>
                                        <th className="px-4 py-2.5">{t('issues.assignee')}</th>
                                    </tr>
                                </thead>
                                <tbody className="divide-y divide-[var(--border-subtle)]">
                                    {issues.map((item) => (
                                        <tr key={item.id} className="hover:bg-[var(--bg-surface)]">
                                            <td
                                                className="px-4 font-mono text-xs font-semibold"
                                                style={{ paddingBlock: 'var(--density-row-py)' }}
                                            >
                                                <Link
                                                    href={`/browse/${item.key}`}
                                                    className="text-[var(--accent-fg)] hover:underline"
                                                >
                                                    {item.key}
                                                </Link>
                                            </td>
                                            <td
                                                className="px-4 text-xs"
                                                style={{ paddingBlock: 'var(--density-row-py)' }}
                                            >
                                                <span className="inline-flex items-center gap-1.5">
                                                    <IssueTypeIcon
                                                        slug={item.issue_type.slug}
                                                        icon={item.issue_type.icon}
                                                        color={item.issue_type.color}
                                                        size={14}
                                                    />
                                                    <span>{item.issue_type.name}</span>
                                                </span>
                                            </td>
                                            <td
                                                className="px-4 font-medium"
                                                style={{ paddingBlock: 'var(--density-row-py)' }}
                                            >
                                                <Link href={`/browse/${item.key}`} className="hover:underline">
                                                    {item.summary}
                                                </Link>
                                            </td>
                                            <td className="px-4" style={{ paddingBlock: 'var(--density-row-py)' }}>
                                                <StatusBadge
                                                    name={item.status.name}
                                                    category={item.status.category}
                                                    className="text-[10px]"
                                                />
                                            </td>
                                            <td
                                                className="px-4 text-xs text-[var(--text-secondary)]"
                                                style={{ paddingBlock: 'var(--density-row-py)' }}
                                            >
                                                <span className="inline-flex items-center gap-1.5">
                                                    <PriorityIcon
                                                        slug={item.priority.slug}
                                                        color={item.priority.color}
                                                        size={13}
                                                    />
                                                    <span>{item.priority.name}</span>
                                                </span>
                                            </td>
                                            <td
                                                className="px-4 text-xs text-[var(--text-secondary)]"
                                                style={{ paddingBlock: 'var(--density-row-py)' }}
                                            >
                                                {item.assignee?.name ?? t('globalCreate.unassigned')}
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
