import { router } from '@inertiajs/react';
import { Loader2, WandSparkles } from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { docsRequest } from '@/lib/docsApi';
import { markdownToTipTap } from '@/lib/markdownAst';
import type { CreatedPageResponse } from '@/types/docs';
import type { IssueDetailDto } from '@/types/issue';

/** Has AI write up an issue as a page, which the person reviews before it is created. */
export function IssueDocDraft({
    issue,
}: {
    issue: Pick<IssueDetailDto, 'id' | 'key' | 'project_id' | 'security_level_id'>;
}) {
    const { t } = useTranslation();
    const [draft, setDraft] = useState<{ title: string; content_markdown: string } | null>(null);
    const [isBusy, setIsBusy] = useState(false);
    const isRestricted = Boolean(issue.security_level_id);

    const write = async () => {
        setIsBusy(true);
        const res = await docsRequest<{ title: string; content_markdown: string }>(
            'POST',
            `/issues/${issue.id}/ai/doc-draft`,
        );
        setIsBusy(false);
        if (res.ok && res.data) setDraft(res.data);
        else toast.error(res.message ?? t('docs.errors.generic'));
    };

    const create = async () => {
        if (!draft) return;
        setIsBusy(true);
        const written = markdownToTipTap(draft.content_markdown);
        const res = await docsRequest<CreatedPageResponse>('POST', `/projects/${issue.project_id}/docs`, {
            title: draft.title.trim(),
            // Someone who may not see the issue must not read about it here.
            access: isRestricted ? 'private' : 'public',
            content_json: {
                type: 'doc',
                content: [
                    {
                        type: 'paragraph',
                        content: [{ type: 'issueEmbed', attrs: { issue_id: issue.id, issue_key: issue.key } }],
                    },
                    ...(Array.isArray(written.content) ? written.content : []),
                ],
            },
        });
        setIsBusy(false);
        if (!res.ok || !res.data) {
            toast.error(res.message ?? t('docs.errors.createFailed'));
            return;
        }
        setDraft(null);
        router.visit(res.data.url);
    };

    return (
        <>
            <Button
                type="button"
                variant="outline"
                size="sm"
                className="gap-1.5 print:hidden"
                disabled={isBusy}
                onClick={() => void write()}
                data-testid="issue-doc-draft"
            >
                {isBusy ? <Loader2 className="size-3.5 animate-spin" /> : <WandSparkles className="size-3.5" />}
                {t('docs.issuePanel.write')}
            </Button>
            {draft && (
                <Dialog open onOpenChange={(open) => !open && !isBusy && setDraft(null)}>
                    <DialogContent className="max-h-[85dvh] max-w-2xl overflow-y-auto">
                        <DialogHeader>
                            <DialogTitle>{t('docs.issuePanel.reviewTitle')}</DialogTitle>
                            <DialogDescription>
                                {t(isRestricted ? 'docs.issuePanel.reviewPrivate' : 'docs.issuePanel.reviewPublic')}
                            </DialogDescription>
                        </DialogHeader>
                        <div className="space-y-3">
                            <div className="space-y-1">
                                <Label htmlFor="doc-draft-title">{t('docs.issuePanel.pageTitle')}</Label>
                                <Input
                                    id="doc-draft-title"
                                    maxLength={255}
                                    value={draft.title}
                                    onChange={(e) => setDraft({ ...draft, title: e.target.value })}
                                />
                            </div>
                            <Textarea
                                rows={16}
                                aria-label={t('docs.issuePanel.reviewTitle')}
                                value={draft.content_markdown}
                                onChange={(e) => setDraft({ ...draft, content_markdown: e.target.value })}
                            />
                            <div className="flex justify-end">
                                <Button
                                    type="button"
                                    size="sm"
                                    disabled={isBusy || !draft.title.trim()}
                                    onClick={() => void create()}
                                    data-testid="issue-doc-create"
                                >
                                    {t('docs.issuePanel.create')}
                                </Button>
                            </div>
                        </div>
                    </DialogContent>
                </Dialog>
            )}
        </>
    );
}
