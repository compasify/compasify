import { Loader2 } from 'lucide-react';
import { type FormEvent, useState } from 'react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { useTranslation } from '@/i18n';
import { sendIssueRequest } from './issueRequest';
import type { IssueMenuIssue } from './IssueActionMenu';

function DialogFooter({
    busy,
    disabled,
    label,
    testId,
    onCancel,
}: {
    busy: boolean;
    disabled: boolean;
    label: string;
    testId: string;
    onCancel: () => void;
}) {
    const { t } = useTranslation();
    return (
        <div className="flex justify-end gap-2 pt-1">
            <Button type="button" variant="outline" size="sm" disabled={busy} onClick={onCancel}>
                {t('common.cancel')}
            </Button>
            <Button type="submit" size="sm" disabled={busy || disabled} data-testid={testId}>
                {busy && <Loader2 className="size-3.5 animate-spin" />}
                {label}
            </Button>
        </div>
    );
}

export function CloneIssueDialog({
    issue,
    canLink,
    onClose,
    onCloned,
}: {
    issue: IssueMenuIssue;
    canLink: boolean;
    onClose: () => void;
    onCloned: () => void;
}) {
    const { t } = useTranslation();
    const [summary, setSummary] = useState(`CLONE - ${issue.summary}`.slice(0, 500));
    const [linkToSource, setLinkToSource] = useState(true);
    const [includeSubtasks, setIncludeSubtasks] = useState(false);
    const [includeLinks, setIncludeLinks] = useState(false);
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState('');
    const canHaveSubtasks = !issue.issue_type.is_subtask && issue.issue_type.hierarchy_level !== 0;

    const submit = async (event: FormEvent) => {
        event.preventDefault();
        const trimmed = summary.trim();
        if (busy || !trimmed) return;
        setBusy(true);
        setError('');
        const result = await sendIssueRequest(
            `/issues/${issue.id}/clone`,
            'POST',
            {
                summary: trimmed,
                link_to_source: linkToSource,
                include_subtasks: includeSubtasks,
                include_links: includeLinks,
            },
            t('issues.cloneFailed'),
        );
        setBusy(false);
        if (result.error !== null || typeof result.body.key !== 'string') {
            setError(result.error ?? t('issues.cloneFailed'));
            return;
        }
        toast.success(t('issues.clonedToast', { key: result.body.key }));
        onClose();
        onCloned();
    };

    const choices = [
        { shown: canLink, checked: linkToSource, set: setLinkToSource, label: t('issues.cloneLinkToSource') },
        {
            shown: canHaveSubtasks,
            checked: includeSubtasks,
            set: setIncludeSubtasks,
            label: t('issues.cloneIncludeSubtasks'),
        },
        { shown: canLink, checked: includeLinks, set: setIncludeLinks, label: t('issues.cloneIncludeLinks') },
    ];

    return (
        <Dialog open onOpenChange={(open) => !open && !busy && onClose()}>
            <DialogContent className="max-w-md" data-testid="clone-issue-dialog" aria-describedby={undefined}>
                <DialogHeader>
                    <DialogTitle>{t('issues.cloneDialogTitle', { key: issue.key })}</DialogTitle>
                </DialogHeader>
                <form className="space-y-4" onSubmit={(event) => void submit(event)}>
                    <div className="space-y-1.5">
                        <Label htmlFor="clone-issue-summary">{t('issues.cloneSummaryLabel')}</Label>
                        <Input
                            id="clone-issue-summary"
                            autoFocus
                            required
                            maxLength={500}
                            value={summary}
                            disabled={busy}
                            onChange={(e) => setSummary(e.target.value)}
                            data-testid="clone-summary-input"
                        />
                    </div>
                    <div className="space-y-2.5 text-xs">
                        {choices
                            .filter((choice) => choice.shown)
                            .map((choice) => (
                                <label key={choice.label} className="flex cursor-pointer items-center gap-2">
                                    <Checkbox
                                        checked={choice.checked}
                                        disabled={busy}
                                        onCheckedChange={(checked) => choice.set(Boolean(checked))}
                                    />
                                    <span>{choice.label}</span>
                                </label>
                            ))}
                    </div>
                    {error && (
                        <p role="alert" className="text-xs text-[var(--danger-fg)]">
                            {error}
                        </p>
                    )}
                    <DialogFooter
                        busy={busy}
                        disabled={!summary.trim()}
                        label={busy ? t('issues.cloning') : t('issues.cloneButton')}
                        testId="clone-submit-btn"
                        onCancel={onClose}
                    />
                </form>
            </DialogContent>
        </Dialog>
    );
}

function isHttpUrl(raw: string): boolean {
    try {
        const parsed = new URL(raw);
        return (parsed.protocol === 'http:' || parsed.protocol === 'https:') && Boolean(parsed.hostname);
    } catch {
        return false;
    }
}

export function WebLinkDialog({ issue, onClose }: { issue: IssueMenuIssue; onClose: () => void }) {
    const { t } = useTranslation();
    const [url, setUrl] = useState('');
    const [title, setTitle] = useState('');
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState('');

    const submit = async (event: FormEvent) => {
        event.preventDefault();
        if (busy) return;
        const trimmedUrl = url.trim();
        if (!isHttpUrl(trimmedUrl)) {
            setError(t('issues.webLinkInvalidUrl'));
            return;
        }
        setBusy(true);
        setError('');
        const result = await sendIssueRequest(
            `/issues/${issue.id}/web-links`,
            'POST',
            { url: trimmedUrl, title: title.trim() || undefined },
            t('issues.webLinkFailed'),
        );
        setBusy(false);
        if (result.error !== null) {
            setError(result.error);
            return;
        }
        toast.success(t('issues.webLinkAdded'));
        onClose();
    };

    return (
        <Dialog open onOpenChange={(open) => !open && !busy && onClose()}>
            <DialogContent className="max-w-md" data-testid="add-web-link-dialog" aria-describedby={undefined}>
                <DialogHeader>
                    <DialogTitle>{`${t('issues.addWebLink')} · ${issue.key}`}</DialogTitle>
                </DialogHeader>
                <form className="space-y-4" onSubmit={(event) => void submit(event)}>
                    <div className="space-y-1.5">
                        <Label htmlFor="web-link-url">{t('issues.webLinkUrlLabel')}</Label>
                        <Input
                            id="web-link-url"
                            type="url"
                            autoFocus
                            required
                            maxLength={2048}
                            placeholder="https://example.com/spec"
                            value={url}
                            disabled={busy}
                            onChange={(e) => setUrl(e.target.value)}
                            data-testid="dialog-web-link-url"
                        />
                    </div>
                    <div className="space-y-1.5">
                        <Label htmlFor="web-link-title">{t('issues.webLinkTitleLabel')}</Label>
                        <Input
                            id="web-link-title"
                            maxLength={255}
                            placeholder={t('issues.webLinkTitlePlaceholder')}
                            value={title}
                            disabled={busy}
                            onChange={(e) => setTitle(e.target.value)}
                            data-testid="dialog-web-link-title"
                        />
                    </div>
                    {error && (
                        <p role="alert" className="text-xs text-[var(--danger-fg)]">
                            {error}
                        </p>
                    )}
                    <DialogFooter
                        busy={busy}
                        disabled={!url.trim()}
                        label={t('common.add')}
                        testId="dialog-web-link-submit"
                        onCancel={onClose}
                    />
                </form>
            </DialogContent>
        </Dialog>
    );
}
