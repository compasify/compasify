import { useEffect, useState } from 'react';
import { DiffBlockInline } from '@/components/docs/VersionHistoryTab';
import { TipTapRenderer } from '@/components/editor/TipTapEditor';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Skeleton } from '@/components/ui/skeleton';
import { useTranslation } from '@/i18n';
import { docsRequest, isUntitled } from '@/lib/docsApi';
import type { PageVersionDetail, PageVersionDiff } from '@/types/docs';

export type SubmittedView = 'submitted' | 'changes';

/** A comparison with the live page has no second version to describe. */
type ChangesSince = Pick<PageVersionDiff, 'title_changed' | 'old_title' | 'new_title' | 'blocks'>;

/** The version that was sent for approval, on its own or against the page as it stands. */
export function SubmittedVersionDialog({
    pageId,
    versionId,
    versionNumber,
    view,
    onViewChange,
    hasNewerChanges,
}: {
    pageId: number;
    versionId: number;
    versionNumber: number | null;
    /** `null` keeps the dialog closed. */
    view: SubmittedView | null;
    onViewChange: (view: SubmittedView | null) => void;
    hasNewerChanges: boolean;
}) {
    const { t } = useTranslation();
    const [version, setVersion] = useState<PageVersionDetail | null>(null);
    const [diff, setDiff] = useState<ChangesSince | null>(null);
    const [error, setError] = useState<string | null>(null);

    useEffect(() => {
        if (!view) return;
        let stale = false;
        setError(null);
        const load = async () => {
            if (view === 'submitted') {
                const res = await docsRequest<PageVersionDetail>('GET', `/docs/${pageId}/versions/${versionId}`);
                if (stale) return;
                if (res.ok && res.data) setVersion(res.data);
                else setError(res.message ?? t('docs.errors.generic'));
            } else {
                setDiff(null);
                const res = await docsRequest<ChangesSince>('GET', `/docs/${pageId}/versions/diff?from=${versionId}`);
                if (stale) return;
                if (res.ok && res.data) setDiff(res.data);
                else setError(res.message ?? t('docs.errors.generic'));
            }
        };
        void load();
        return () => {
            stale = true;
        };
    }, [view, pageId, versionId, t]);

    const changed = diff?.blocks.filter((block) => block.kind !== 'unchanged') ?? [];

    return (
        <Dialog open={view !== null} onOpenChange={(open) => !open && onViewChange(null)}>
            <DialogContent
                className="max-w-3xl"
                data-testid="approval-submitted-version"
                header={
                    <DialogHeader>
                        <DialogTitle>{t('docs.approvals.submittedTitle', { number: versionNumber ?? '' })}</DialogTitle>
                        {hasNewerChanges && (
                            <div className="flex flex-wrap gap-2">
                                <Button
                                    type="button"
                                    size="sm"
                                    variant={view === 'submitted' ? 'secondary' : 'ghost'}
                                    aria-pressed={view === 'submitted'}
                                    onClick={() => onViewChange('submitted')}
                                >
                                    {t('docs.approvals.viewSubmitted')}
                                </Button>
                                <Button
                                    type="button"
                                    size="sm"
                                    variant={view === 'changes' ? 'secondary' : 'ghost'}
                                    aria-pressed={view === 'changes'}
                                    onClick={() => onViewChange('changes')}
                                >
                                    {t('docs.approvals.compareCurrent')}
                                </Button>
                            </div>
                        )}
                    </DialogHeader>
                }
            >
                {error ? (
                    <p className="text-sm text-[var(--danger-fg)]" role="alert">
                        {error}
                    </p>
                ) : view === 'submitted' ? (
                    version ? (
                        <div className="min-w-0 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-4">
                            <h3 className="mb-3 text-xl font-bold wrap-anywhere text-[var(--text-primary)]">
                                {isUntitled(version.title) ? t('docs.untitled') : version.title}
                            </h3>
                            <div className="doc-prose">
                                <TipTapRenderer doc={version.content_json} />
                            </div>
                        </div>
                    ) : (
                        <Skeleton className="h-40 w-full" />
                    )
                ) : diff ? (
                    <div className="min-w-0 space-y-2">
                        {diff.title_changed && (
                            <p className="text-sm font-semibold wrap-anywhere text-[var(--text-primary)]">
                                {diff.old_title || t('docs.untitled')} → {diff.new_title || t('docs.untitled')}
                            </p>
                        )}
                        {changed.length === 0 && !diff.title_changed ? (
                            <p className="rounded-lg border border-dashed border-[var(--border-default)] px-4 py-8 text-center text-sm text-[var(--text-muted)]">
                                {t('docs.approvals.sameWording')}
                            </p>
                        ) : (
                            diff.blocks.map((block, index) => <DiffBlockInline key={index} block={block} />)
                        )}
                    </div>
                ) : (
                    <Skeleton className="h-40 w-full" />
                )}
            </DialogContent>
        </Dialog>
    );
}
