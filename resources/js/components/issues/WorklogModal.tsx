import { router } from '@inertiajs/react';
import { Clock } from 'lucide-react';
import { useState } from 'react';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';

export function WorklogModal({
    issueId,
    open,
    onOpenChange,
    onUpdated,
}: {
    issueId: number;
    open: boolean;
    onOpenChange: (open: boolean) => void;
    onUpdated?: () => void;
}) {
    const { t } = useTranslation();
    const [timeSpent, setTimeSpent] = useState('1h');
    const [remainingEstimate, setRemainingEstimate] = useState('');
    const [description, setDescription] = useState('');
    const [submitting, setSubmitting] = useState(false);
    const [error, setError] = useState<string | null>(null);

    const submit = (e: React.FormEvent) => {
        e.preventDefault();
        setSubmitting(true);
        setError(null);
        router.post(
            `/issues/${issueId}/worklogs`,
            {
                time_spent: timeSpent.trim(),
                remaining_estimate: remainingEstimate.trim() || null,
                description: description.trim() || null,
            },
            {
                preserveState: true,
                preserveScroll: true,
                onSuccess: () => {
                    setTimeSpent('1h');
                    setRemainingEstimate('');
                    setDescription('');
                    onOpenChange(false);
                    onUpdated?.();
                },
                onError: (errors) => {
                    const first = Object.values(errors)[0];
                    setError(typeof first === 'string' ? first : t('ui.invalidWorklog'));
                },
                onFinish: () => setSubmitting(false),
            },
        );
    };

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="max-w-md" data-testid="worklog-modal">
                <DialogHeader>
                    <DialogTitle className="flex items-center gap-2">
                        <Clock className="h-4 w-4 text-[var(--accent-fg)]" />
                        <span>{t('issues.logWorkTitle')}</span>
                    </DialogTitle>
                </DialogHeader>
                <form onSubmit={submit} className="space-y-3.5">
                    {error && (
                        <div className="rounded-md bg-[var(--danger-bg)] px-3 py-2 text-xs text-[var(--danger-fg)]">
                            {error}
                        </div>
                    )}
                    <div className="space-y-1">
                        <Label htmlFor="wl-spent">{t('issues.timeSpentInputLabel')}</Label>
                        <Input
                            id="wl-spent"
                            value={timeSpent}
                            onChange={(e) => setTimeSpent(e.target.value)}
                            placeholder="1d 2h 30m"
                            data-testid="worklog-time-input"
                            required
                        />
                        <p className="text-[11px] text-[var(--text-muted)]">{t('issues.timeSpentHint')}</p>
                    </div>
                    <div className="space-y-1">
                        <Label htmlFor="wl-rem">{t('issues.remainingEstimateInputLabel')}</Label>
                        <Input
                            id="wl-rem"
                            value={remainingEstimate}
                            onChange={(e) => setRemainingEstimate(e.target.value)}
                            placeholder="4h"
                        />
                    </div>
                    <div className="space-y-1">
                        <Label htmlFor="wl-desc">{t('issues.workDescriptionLabel')}</Label>
                        <Textarea
                            id="wl-desc"
                            value={description}
                            onChange={(e) => setDescription(e.target.value)}
                            rows={3}
                        />
                    </div>
                    <div className="flex justify-end gap-2 pt-2">
                        <Button type="button" variant="ghost" onClick={() => onOpenChange(false)}>
                            {t('common.cancel')}
                        </Button>
                        <Button type="submit" disabled={submitting} data-testid="worklog-submit-btn">
                            {submitting ? t('common.saving') : t('common.save')}
                        </Button>
                    </div>
                </form>
            </DialogContent>
        </Dialog>
    );
}
