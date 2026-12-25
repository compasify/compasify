import { Check, Search } from 'lucide-react';
import { useEffect, useState } from 'react';
import { IssueTypeIcon, StatusBadge } from '@/components/icons/JiraIcons';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { useTranslation } from '@/i18n';
import { apiRequest } from '@/lib/http';
import type { WhiteboardIssue } from '@/types/whiteboard';

export async function findIssues(query: string, projectId?: number | null): Promise<WhiteboardIssue[] | null> {
    const params = new URLSearchParams({ q: query });
    if (projectId) params.set('project_id', String(projectId));
    const res = await apiRequest<{ issues: WhiteboardIssue[] }>(`/docs/issue-search?${params.toString()}`);
    return res.ok ? (res.data?.issues ?? []) : null;
}

/** Picks existing issues to place on the board. */
export function IssuePickerDialog({
    projectId,
    onPick,
    onClose,
}: {
    projectId: number | null;
    onPick: (issues: WhiteboardIssue[]) => void;
    onClose: () => void;
}) {
    const { t } = useTranslation();
    const [query, setQuery] = useState('');
    const [everywhere, setEverywhere] = useState(false);
    const [found, setFound] = useState<WhiteboardIssue[] | null>(null);
    const [failed, setFailed] = useState(false);
    const [picked, setPicked] = useState<Map<number, WhiteboardIssue>>(new Map());

    useEffect(() => {
        let active = true;
        const timer = window.setTimeout(
            () => {
                void findIssues(query.trim(), everywhere ? undefined : projectId).then((issues) => {
                    if (!active) return;
                    setFailed(issues === null);
                    setFound(issues ?? []);
                });
            },
            query ? 200 : 0,
        );
        return () => {
            active = false;
            window.clearTimeout(timer);
        };
    }, [query, everywhere, projectId]);

    const toggle = (issue: WhiteboardIssue) => {
        const next = new Map(picked);
        if (!next.delete(issue.id)) next.set(issue.id, issue);
        setPicked(next);
    };

    return (
        <Dialog open onOpenChange={(open) => !open && onClose()}>
            <DialogContent className="max-w-lg" data-testid="whiteboard-issue-picker">
                <DialogHeader>
                    <DialogTitle>{t('whiteboardHub.addIssues')}</DialogTitle>
                    <DialogDescription>{t('whiteboardHub.addIssuesHint')}</DialogDescription>
                </DialogHeader>
                <div className="mt-4 space-y-3">
                    <div className="relative">
                        <Search className="absolute top-1/2 left-3 h-4 w-4 -translate-y-1/2 text-[var(--text-muted)]" />
                        <Input
                            autoFocus
                            value={query}
                            onChange={(event) => setQuery(event.target.value)}
                            placeholder={t('whiteboardHub.searchIssues')}
                            aria-label={t('whiteboardHub.searchIssues')}
                            className="pl-9"
                        />
                    </div>
                    {projectId && (
                        <label className="flex cursor-pointer items-center gap-2 text-sm text-[var(--text-secondary)]">
                            <Checkbox
                                checked={everywhere}
                                onCheckedChange={(checked) => setEverywhere(checked === true)}
                            />
                            {t('whiteboardHub.allProjects')}
                        </label>
                    )}
                    <ul className="h-72 overflow-y-auto rounded-md border border-[var(--border-default)]">
                        {found?.length === 0 && (
                            <li className="p-6 text-center text-sm text-[var(--text-muted)]">
                                {t(failed ? 'errors.serverErrorTitle' : 'common.noResults')}
                            </li>
                        )}
                        {found?.map((issue) => (
                            <li key={issue.id}>
                                <button
                                    type="button"
                                    aria-pressed={picked.has(issue.id)}
                                    onClick={() => toggle(issue)}
                                    className="flex w-full cursor-pointer items-center gap-2 px-3 py-2 text-left text-sm hover:bg-[var(--bg-hover)]"
                                >
                                    <Check
                                        className={`h-4 w-4 shrink-0 text-[var(--accent-fg)] ${picked.has(issue.id) ? '' : 'invisible'}`}
                                    />
                                    <IssueTypeIcon
                                        slug={issue.issue_type.slug}
                                        icon={issue.issue_type.icon}
                                        color={issue.issue_type.color}
                                        size={14}
                                    />
                                    <span className="shrink-0 font-mono text-xs text-[var(--text-muted)]">
                                        {issue.key}
                                    </span>
                                    <span className="min-w-0 flex-1 truncate">{issue.summary}</span>
                                    <StatusBadge name={issue.status.name} category={issue.status.category} />
                                </button>
                            </li>
                        ))}
                    </ul>
                    <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                        <Button type="button" variant="ghost" onClick={onClose}>
                            {t('common.cancel')}
                        </Button>
                        <Button type="button" disabled={picked.size === 0} onClick={() => onPick([...picked.values()])}>
                            {t('whiteboardHub.addIssuesCount', { count: String(picked.size) })}
                        </Button>
                    </div>
                </div>
            </DialogContent>
        </Dialog>
    );
}
