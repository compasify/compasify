import { router } from '@inertiajs/react';
import { Clock } from 'lucide-react';
import { useState } from 'react';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { DurationHint } from './DurationHint';

function localToday(): string {
    const now = new Date();
    return new Date(now.getTime() - now.getTimezoneOffset() * 60_000).toISOString().slice(0, 10);
}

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
    const [workDate, setWorkDate] = useState('');
    const [submitting, setSubmitting] = useState(false);
    const [errors, setErrors] = useState<Record<string, string>>({});

    const submit = (e: React.FormEvent) => {
        e.preventDefault();
        setSubmitting(true);
        setErrors({});
        router.post(
            `/issues/${issueId}/worklogs`,
            {
                time_spent: timeSpent.trim(),
                // Midday keeps the entry on the chosen day in nearby time zones.
                started_at:
                    workDate && workDate !== localToday() ? new Date(`${workDate}T12:00:00`).toISOString() : null,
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
                    setWorkDate('');
                    onOpenChange(false);
                    onUpdated?.();
                },
                onError: setErrors,
                onFinish: () => setSubmitting(false),
            },
        );
    };

    const { time_spent: timeError, remaining_estimate: remainingError, ...otherErrors } = errors;
    const formError = Object.values(otherErrors)[0];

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
                    {formError && (
                        <div className="rounded-md bg-[var(--danger-bg)] px-3 py-2 text-xs text-[var(--danger-fg)]">
                            {formError}
                        </div>
                    )}
                    <div className="grid gap-3 sm:grid-cols-2">
                        <div className="space-y-1">
                            <Label htmlFor="wl-spent">{t('issues.timeSpentInputLabel')}</Label>
                            <Input
                                id="wl-spent"
                                value={timeSpent}
                                onChange={(e) => {
                                    setTimeSpent(e.target.value);
                                    setErrors({});
                                }}
                                placeholder="2w 4d 6h 45m"
                                data-testid="worklog-time-input"
                                aria-describedby="worklog-time-hint"
                                aria-invalid={Boolean(timeError)}
                                required
                            />
                            <DurationHint id="worklog-time-hint" value={timeSpent} error={timeError} />
                        </div>
                        <div className="space-y-1">
                            <Label htmlFor="wl-rem">{t('issues.remainingEstimateInputLabel')}</Label>
                            <Input
                                id="wl-rem"
                                value={remainingEstimate}
                                onChange={(e) => {
                                    setRemainingEstimate(e.target.value);
                                    setErrors({});
                                }}
                                placeholder="4h"
                                aria-describedby="worklog-remaining-hint"
                                aria-invalid={Boolean(remainingError)}
                            />
                            <DurationHint
                                id="worklog-remaining-hint"
                                value={remainingEstimate}
                                error={remainingError}
                            />
                        </div>
                    </div>
                    <div
                        data-testid="worklog-format-guide"
                        className="space-y-1.5 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2 text-[11px] text-[var(--text-secondary)]"
                    >
                        <p>
                            {t('issues.timeFormatUse')}{' '}
                            <code className="rounded bg-[var(--bg-subtle)] px-1 py-0.5 font-mono font-medium text-[var(--text-primary)]">
                                2w 4d 6h 45m
                            </code>
                        </p>
                        <ul className="grid grid-cols-2 gap-x-4 gap-y-0.5 text-[var(--text-muted)]">
                            <li>
                                <code className="font-mono font-semibold text-[var(--text-primary)]">w</code> ={' '}
                                {t('issues.timeUnitWeeks')}
                            </li>
                            <li>
                                <code className="font-mono font-semibold text-[var(--text-primary)]">d</code> ={' '}
                                {t('issues.timeUnitDays')}
                            </li>
                            <li>
                                <code className="font-mono font-semibold text-[var(--text-primary)]">h</code> ={' '}
                                {t('issues.timeUnitHours')}
                            </li>
                            <li>
                                <code className="font-mono font-semibold text-[var(--text-primary)]">m</code> ={' '}
                                {t('issues.timeUnitMinutes')}
                            </li>
                        </ul>
                    </div>
                    <div className="space-y-1">
                        <Label htmlFor="wl-date">{t('issues.workDateLabel')}</Label>
                        <Input
                            id="wl-date"
                            type="date"
                            max={localToday()}
                            value={workDate || localToday()}
                            onChange={(e) => setWorkDate(e.target.value)}
                            data-testid="worklog-date-input"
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
