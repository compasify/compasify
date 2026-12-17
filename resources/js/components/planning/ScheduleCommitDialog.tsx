import { Check, Undo2 } from 'lucide-react';
import { useEffect, useState } from 'react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { useTranslation } from '@/i18n';
import { buildJsonHeaders } from '@/lib/http';

export interface ProposedScheduleChange {
    issueId: number;
    key: string;
    summary: string;
    beforeStart: string | null;
    beforeEnd: string | null;
    afterStart: string | null;
    afterEnd: string | null;
    levelingDelayMinutes?: number;
}

interface ScheduleCommitDialogProps {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    projectId: number;
    sourceKind: 'what_if' | 'level_resources' | 'auto_shift';
    changes: ProposedScheduleChange[];
    onApplied: (result: { undoToken: string; appliedCount: number; summary: string }) => void;
}

export function ScheduleCommitDialog({
    open,
    onOpenChange,
    projectId,
    sourceKind,
    changes,
    onApplied,
}: ScheduleCommitDialogProps) {
    const { t } = useTranslation();
    const [selected, setSelected] = useState<Set<number>>(() => new Set(changes.map((c) => c.issueId)));
    const [submitting, setSubmitting] = useState(false);

    useEffect(() => {
        if (open) setSelected(new Set(changes.map((c) => c.issueId)));
    }, [open, changes]);

    const toggle = (issueId: number) => {
        setSelected((prev) => {
            const next = new Set(prev);
            if (next.has(issueId)) next.delete(issueId);
            else next.add(issueId);
            return next;
        });
    };

    const apply = async () => {
        const chosen = changes.filter((c) => selected.has(c.issueId));
        if (chosen.length === 0) return;
        setSubmitting(true);
        try {
            const response = await fetch(`/projects/${projectId}/schedule-commits`, {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify({
                    source_kind: sourceKind,
                    changes: chosen.map((c) => ({
                        issue_id: c.issueId,
                        start_date: c.afterStart,
                        due_date: c.afterEnd,
                        ...(c.levelingDelayMinutes !== undefined
                            ? { leveling_delay_minutes: c.levelingDelayMinutes }
                            : {}),
                    })),
                }),
            });
            const body = (await response.json()) as {
                undoToken?: string;
                appliedCount?: number;
                summary?: string;
                message?: string;
                errors?: Record<string, string[]>;
            };
            if (!response.ok || !body.undoToken) {
                const errText = body.errors
                    ? Object.values(body.errors).flat().join(' ')
                    : (body.message ?? response.statusText);
                toast.error(errText);
                return;
            }
            toast.success(t('planning.commitApplied', { n: body.appliedCount ?? chosen.length }));
            onApplied({
                undoToken: body.undoToken,
                appliedCount: body.appliedCount ?? chosen.length,
                summary: body.summary ?? '',
            });
            onOpenChange(false);
        } finally {
            setSubmitting(false);
        }
    };

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="max-w-2xl">
                <DialogHeader>
                    <DialogTitle>{t('planning.reviewAndApplyTitle')}</DialogTitle>
                    <DialogDescription>{t('planning.reviewAndApplyDesc')}</DialogDescription>
                </DialogHeader>
                <div className="max-h-80 overflow-auto rounded-md border border-[var(--border-default)]">
                    <table className="w-full text-left text-xs">
                        <thead className="sticky top-0 bg-[var(--bg-surface)] text-[var(--text-muted)]">
                            <tr>
                                <th className="w-8 p-2">
                                    <Checkbox
                                        checked={selected.size === changes.length && changes.length > 0}
                                        onCheckedChange={(checked) =>
                                            setSelected(checked ? new Set(changes.map((c) => c.issueId)) : new Set())
                                        }
                                        aria-label={t('planning.all')}
                                    />
                                </th>
                                <th className="p-2">{t('planning.exchange.task')}</th>
                                <th className="p-2">{t('planning.before')}</th>
                                <th className="p-2">{t('planning.after')}</th>
                            </tr>
                        </thead>
                        <tbody className="divide-y divide-[var(--border-subtle)]">
                            {changes.map((item) => (
                                <tr key={item.issueId} className="hover:bg-[var(--bg-hover)]">
                                    <td className="p-2">
                                        <Checkbox
                                            checked={selected.has(item.issueId)}
                                            onCheckedChange={() => toggle(item.issueId)}
                                            aria-label={item.key}
                                        />
                                    </td>
                                    <td className="p-2">
                                        <span className="font-mono font-semibold text-[var(--accent-fg)]">
                                            {item.key}
                                        </span>{' '}
                                        <span className="text-[var(--text-primary)]">{item.summary}</span>
                                    </td>
                                    <td className="p-2 font-mono text-[var(--text-muted)]">
                                        {item.beforeStart ?? '—'} → {item.beforeEnd ?? '—'}
                                    </td>
                                    <td className="p-2 font-mono font-medium text-[var(--text-primary)]">
                                        {item.afterStart ?? '—'} → {item.afterEnd ?? '—'}
                                    </td>
                                </tr>
                            ))}
                        </tbody>
                    </table>
                </div>
                <div className="flex justify-end gap-2 pt-2">
                    <Button type="button" variant="outline" onClick={() => onOpenChange(false)} disabled={submitting}>
                        {t('common.cancel')}
                    </Button>
                    <Button type="button" onClick={() => void apply()} disabled={submitting || selected.size === 0}>
                        <Check className="mr-1.5 h-3.5 w-3.5" />
                        {submitting ? t('common.saving') : t('planning.applySelected', { n: selected.size })}
                    </Button>
                </div>
            </DialogContent>
        </Dialog>
    );
}

export function UndoCommitBanner({
    projectId,
    undoToken,
    summary,
    onUndone,
}: {
    projectId: number;
    undoToken: string;
    summary: string;
    onUndone: () => void;
}) {
    const { t } = useTranslation();
    const [undoing, setUndoing] = useState(false);

    const handleUndo = async () => {
        setUndoing(true);
        try {
            const response = await fetch(`/projects/${projectId}/schedule-commits/${undoToken}/undo`, {
                method: 'POST',
                headers: buildJsonHeaders(),
            });
            const body = (await response.json()) as { revertedCount?: number; message?: string };
            if (!response.ok) {
                toast.error(body.message ?? response.statusText);
                return;
            }
            toast.success(t('planning.commitUndone', { n: body.revertedCount ?? 0 }));
            onUndone();
        } finally {
            setUndoing(false);
        }
    };

    return (
        <div
            role="status"
            className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] px-3 py-2 text-xs"
        >
            <span className="text-[var(--text-primary)]">{summary || t('planning.recentCommitNotice')}</span>
            <Button
                type="button"
                size="sm"
                variant="outline"
                className="h-7 gap-1 text-xs"
                onClick={() => void handleUndo()}
                disabled={undoing}
            >
                <Undo2 className="h-3.5 w-3.5" />
                {undoing ? t('common.loading') : t('planning.undoCommit')}
            </Button>
        </div>
    );
}
