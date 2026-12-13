import { Link, router } from '@inertiajs/react';
import { type MouseEvent, type ReactNode, useEffect, useState } from 'react';
import { type IssuePreviewData, IssueSlideOver } from '@/components/boards/IssueSlideOver';
import { Dialog, DialogContent, DialogTitle } from '@/components/ui/dialog';
import { useProjectPreferences } from '@/hooks/useProjectPreferences';
import { useTranslation } from '@/i18n';
import type { BoardIssueDto } from '@/types/board';

export function useIssueSelection(projectId: number) {
    const { preferences } = useProjectPreferences(projectId);
    const mode = preferences.issueMode ?? 'sidebar';
    const [selectedIssue, setSelectedIssue] = useState<{ id: number; fullUrl: string } | null>(null);

    function selectIssue(issue: BoardIssueDto) {
        if (mode === 'page') router.visit(`/browse/${issue.key}`);
        else setSelectedIssue({ id: issue.id, fullUrl: `/browse/${issue.key}` });
    }

    return { mode, selectedIssue, setSelectedIssue, selectIssue };
}

export function ProjectIssuePreview({ projectId, children }: { projectId: number; children: ReactNode }) {
    const { mode, selectedIssue, setSelectedIssue } = useIssueSelection(projectId);

    function openPreview(event: MouseEvent<HTMLDivElement>) {
        if (
            mode === 'page' ||
            event.defaultPrevented ||
            event.button !== 0 ||
            event.metaKey ||
            event.ctrlKey ||
            event.shiftKey ||
            event.altKey
        )
            return;
        if (!(event.target instanceof Element)) return;
        const link = event.target.closest<HTMLAnchorElement>('a[data-issue-preview]');
        if (!link || link.target || link.hasAttribute('download')) return;
        const id = Number(link.dataset.issuePreview);
        if (!Number.isSafeInteger(id) || id <= 0) return;
        event.preventDefault();
        event.stopPropagation();
        setSelectedIssue({ id, fullUrl: link.pathname });
    }

    return (
        <div className="w-full" onClickCapture={openPreview}>
            {children}
            {mode !== 'page' && selectedIssue && (
                <IssuePreview
                    key={selectedIssue.id}
                    projectId={projectId}
                    issueId={selectedIssue.id}
                    fullUrl={selectedIssue.fullUrl}
                    mode={mode}
                    onClose={() => setSelectedIssue(null)}
                />
            )}
        </div>
    );
}

export function IssuePreview({
    fullUrl,
    projectId,
    issueId,
    mode,
    onClose,
    onRefresh,
}: {
    projectId: number;
    issueId: number;
    fullUrl: string;
    mode: 'sidebar' | 'modal';
    onClose: () => void;
    onRefresh?: () => void;
}) {
    const { t } = useTranslation();
    const [data, setData] = useState<IssuePreviewData>();
    const [failed, setFailed] = useState(false);
    const [revision, setRevision] = useState(0);

    useEffect(() => {
        const controller = new AbortController();
        const { signal } = controller;
        async function load() {
            try {
                const response = await fetch(`/projects/${projectId}/issues/${issueId}/preview`, {
                    headers: { Accept: 'application/json' },
                    signal,
                });
                if (!response.ok) {
                    if (!signal.aborted && [401, 403, 404, 410].includes(response.status)) setData(undefined);
                    throw new Error();
                }
                const preview: IssuePreviewData = await response.json();
                if (!signal.aborted) {
                    setData(preview);
                    setFailed(false);
                }
            } catch {
                if (!signal.aborted) setFailed(true);
            }
        }
        void load();
        return () => controller.abort();
    }, [projectId, issueId, revision]);

    if (!data) {
        return (
            <Dialog open onOpenChange={(next) => !next && onClose()}>
                <DialogContent aria-describedby={undefined}>
                    <DialogTitle className="pr-8 text-sm" role={failed ? 'alert' : 'status'}>
                        {failed ? t('agile.board.requestFailed') : t('common.loading')}
                    </DialogTitle>
                    {failed && (
                        <Link href={fullUrl} className="text-sm text-[var(--accent-fg)] hover:underline">
                            {t('search.navigator.openFullIssue')}
                        </Link>
                    )}
                </DialogContent>
            </Dialog>
        );
    }
    return (
        <IssueSlideOver
            {...data}
            open
            mode={mode}
            refreshFailed={failed}
            onClose={onClose}
            onUpdated={(pageRefreshed) => {
                setRevision((value) => value + 1);
                if (!pageRefreshed) {
                    if (onRefresh) onRefresh();
                    else router.reload();
                }
            }}
        />
    );
}
