import { Loader2, WandSparkles } from 'lucide-react';
import { useEffect, useState } from 'react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { Combobox } from '@/components/ui/combobox';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import type { SuggestedIssue } from '@/components/shell/IssueAiDraft';
import { useTranslation } from '@/i18n';
import { docsRequest } from '@/lib/docsApi';
import { markdownToTipTap } from '@/lib/markdownAst';
import type { Project } from '@/types/org';
import type { ConvertedIssue } from './ConvertSelectionToIssueModal';

type Suggestion = SuggestedIssue & { id: number; chosen: boolean };

/** Suggests the issues a page calls for and creates the ones the person keeps. */
export function PageIssueDraftsDialog({
    onOpenChange,
    pageId,
    defaultProjectId,
    onCreated,
}: {
    onOpenChange: (open: boolean) => void;
    pageId: number;
    defaultProjectId: number | null;
    onCreated: (issues: ConvertedIssue[]) => void;
}) {
    const { t } = useTranslation();
    const [projects, setProjects] = useState<Project[] | null>(null);
    const [projectId, setProjectId] = useState('');
    const [suggestions, setSuggestions] = useState<Suggestion[] | null>(null);
    const [isCut, setIsCut] = useState(false);
    const [isBusy, setIsBusy] = useState(false);
    const chosen = suggestions?.filter((issue) => issue.chosen && issue.summary.trim()) ?? [];

    useEffect(() => {
        void docsRequest<{ projects: Project[] }>('GET', '/issues/create-meta').then((res) => {
            if (!res.ok || !res.data) {
                toast.error(res.message ?? t('docs.errors.generic'));
                return;
            }
            setProjects(res.data.projects);
            const project = res.data.projects.find((p) => p.id === defaultProjectId) ?? res.data.projects[0];
            if (project) setProjectId(String(project.id));
        });
    }, [defaultProjectId, t]);

    const suggest = async () => {
        setIsBusy(true);
        const res = await docsRequest<{ issues: SuggestedIssue[]; is_cut: boolean }>(
            'POST',
            `/docs/${pageId}/ai/issue-drafts`,
            { project_id: Number(projectId) },
        );
        setIsBusy(false);
        if (!res.ok || !res.data) {
            toast.error(res.message ?? t('docs.errors.generic'));
            return;
        }
        setSuggestions(res.data.issues.map((issue, id) => ({ ...issue, id, chosen: true })));
        setIsCut(res.data.is_cut);
    };

    const change = (id: number, changes: Partial<Suggestion>) =>
        setSuggestions((prev) => prev?.map((issue) => (issue.id === id ? { ...issue, ...changes } : issue)) ?? null);

    const create = async () => {
        setIsBusy(true);
        const created: ConvertedIssue[] = [];
        const createdIds = new Set<number>();
        for (const issue of chosen) {
            const res = await docsRequest<ConvertedIssue>('POST', `/docs/${pageId}/convert-to-issue`, {
                project_id: Number(projectId),
                issue_type_id: issue.issue_type_id ?? undefined,
                priority_id: issue.priority_id ?? undefined,
                summary: issue.summary.trim(),
                description_json: issue.description_markdown ? markdownToTipTap(issue.description_markdown) : undefined,
            });
            if (!res.ok || !res.data) {
                toast.error(res.message ?? t('docs.errors.generic'));
                break;
            }
            created.push(res.data);
            createdIds.add(issue.id);
        }
        setIsBusy(false);
        if (created.length > 0) {
            onCreated(created);
            toast.success(t('docs.issueDrafts.created', { count: created.length }));
        }
        if (created.length === chosen.length) onOpenChange(false);
        else setSuggestions((prev) => prev?.filter((issue) => !createdIds.has(issue.id)) ?? null);
    };

    return (
        <Dialog open onOpenChange={(open) => !isBusy && onOpenChange(open)}>
            <DialogContent className="max-h-[85dvh] max-w-2xl overflow-y-auto" data-testid="page-issue-drafts">
                <DialogHeader>
                    <DialogTitle>{t('docs.issueDrafts.title')}</DialogTitle>
                    <DialogDescription>{t('docs.issueDrafts.description')}</DialogDescription>
                </DialogHeader>
                {projects?.length === 0 ? (
                    <p className="text-sm text-[var(--text-secondary)]">{t('docs.convert.noProjects')}</p>
                ) : (
                    <div className="space-y-3">
                        {suggestions === null && (
                            <div className="space-y-1">
                                <Label>{t('docs.convert.project')}</Label>
                                <Combobox
                                    options={(projects ?? []).map((p) => ({
                                        value: String(p.id),
                                        label: `${p.name} (${p.key})`,
                                        keywords: p.key,
                                    }))}
                                    value={projectId}
                                    onValueChange={setProjectId}
                                    placeholder={t('docs.convert.project')}
                                    searchPlaceholder={t('common.search')}
                                    emptyText={t('common.noResults')}
                                />
                            </div>
                        )}
                        {suggestions?.length === 0 && (
                            <p className="text-sm text-[var(--text-secondary)]">{t('docs.issueDrafts.none')}</p>
                        )}
                        {isCut && <p className="text-xs text-[var(--text-muted)]">{t('docs.issueDrafts.cut')}</p>}
                        {suggestions && suggestions.length > 0 && (
                            <ul className="space-y-2">
                                {suggestions.map((issue) => (
                                    <li
                                        key={issue.id}
                                        className="flex items-start gap-2 rounded-md border border-[var(--border-subtle)] p-2.5"
                                    >
                                        <input
                                            type="checkbox"
                                            className="mt-2.5 accent-[var(--accent-primary)]"
                                            checked={issue.chosen}
                                            aria-label={issue.summary}
                                            onChange={(e) => change(issue.id, { chosen: e.target.checked })}
                                        />
                                        <div className="min-w-0 flex-1 space-y-1">
                                            <Input
                                                value={issue.summary}
                                                maxLength={255}
                                                aria-label={t('globalCreate.summaryLabel')}
                                                onChange={(e) => change(issue.id, { summary: e.target.value })}
                                            />
                                            {issue.description_markdown && (
                                                <p className="line-clamp-3 whitespace-pre-line text-xs text-[var(--text-muted)]">
                                                    {issue.description_markdown}
                                                </p>
                                            )}
                                        </div>
                                    </li>
                                ))}
                            </ul>
                        )}
                        <div className="flex justify-end">
                            {suggestions === null || suggestions.length === 0 ? (
                                <Button
                                    type="button"
                                    size="sm"
                                    className="gap-1"
                                    disabled={isBusy || !projectId}
                                    onClick={() => void suggest()}
                                    data-testid="page-issue-drafts-suggest"
                                >
                                    {isBusy ? (
                                        <Loader2 className="size-3.5 animate-spin" />
                                    ) : (
                                        <WandSparkles className="size-3.5" />
                                    )}
                                    {t('docs.issueDrafts.suggest')}
                                </Button>
                            ) : (
                                <Button
                                    type="button"
                                    size="sm"
                                    className="gap-1"
                                    disabled={isBusy || chosen.length === 0}
                                    onClick={() => void create()}
                                    data-testid="page-issue-drafts-create"
                                >
                                    {isBusy && <Loader2 className="size-3.5 animate-spin" />}
                                    {t('docs.issueDrafts.create', { count: chosen.length })}
                                </Button>
                            )}
                        </div>
                    </div>
                )}
            </DialogContent>
        </Dialog>
    );
}
