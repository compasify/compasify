import { AlertTriangle } from 'lucide-react';
import { ruleLabel, stepHeading } from '@/components/approvals/labels';
import { PersonChip } from '@/components/approvals/PersonChip';
import { ReviewerPicker } from '@/components/approvals/ReviewerPicker';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';
import type { ApproverChoices, ApproverPreviewDto, ApproverPreviewStep } from '@/types/approvals';
import { getInitials } from '@/lib/utils';

const MAX_REVIEWERS = 25;

/** Stands in while the approvers are being looked up, or when that failed. */
export function PreviewStatus({ error, onRetry }: { error: string | null; onRetry: () => void }) {
    const { t } = useTranslation();
    if (!error) return <p className="text-xs text-[var(--text-muted)]">{t('common.loading')}</p>;
    return (
        <div className="flex flex-wrap items-center gap-2 text-xs text-[var(--danger-fg)]" role="alert">
            <span className="wrap-anywhere">{error}</span>
            <Button type="button" size="sm" variant="outline" className="max-sm:h-11" onClick={onRetry}>
                {t('approvalPreview.retry')}
            </Button>
        </div>
    );
}

/** Shows, before sending, who each step asks; a step that needs someone is filled in place. */
export function ApproverPreview({
    preview,
    choices,
    onChoose,
    searchUrl,
    currentUserId,
    disabled = false,
}: {
    preview: ApproverPreviewDto;
    choices: ApproverChoices;
    onChoose: (choices: ApproverChoices) => void;
    /** Lists the people who may review the item. */
    searchUrl: string;
    currentUserId: number | null;
    disabled?: boolean;
}) {
    const { t } = useTranslation();

    const reason = (step: ApproverPreviewStep, left: number) => {
        switch (step.choice_reason) {
            case 'no_team_lead':
                return t('approvalPreview.noTeamLead');
            case 'submitter_is_team_lead':
                return t('approvalPreview.youAreTeamLead');
            case 'no_eligible_approver':
                return t('approvalPreview.nobodyFound');
            case 'not_enough_approvers':
                return left > 0 ? t('approvalPreview.needMore', { count: left }) : t('approvalPreview.enough');
            default:
                return t('approvalPreview.youPick');
        }
    };

    return (
        <ol className="space-y-2" data-testid="approver-preview">
            {preview.steps.map((step) => {
                const picked = choices[step.step] ?? [];
                const left = Math.max(0, step.missing - picked.length);
                const choose = (users: typeof picked) => onChoose({ ...choices, [step.step]: users });
                // Whoever sends it cannot stand in for someone the flow requires.
                const notMe = step.required_by_flow && currentUserId !== null ? [currentUserId] : [];
                return (
                    <li
                        key={step.step}
                        className="min-w-0 space-y-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2 text-xs"
                        data-testid={`approver-preview-step-${step.step}`}
                    >
                        <div className="flex flex-wrap items-center justify-between gap-2">
                            <p className="min-w-0 font-semibold wrap-anywhere text-[var(--text-primary)]">
                                {stepHeading(step.name, step.step, preview.steps.length, t)}
                            </p>
                            <p className="text-[var(--text-muted)]">{ruleLabel(step.rule.mode, step.rule.count, t)}</p>
                        </div>
                        {step.approvers.length > 0 && (
                            <ul className="flex flex-wrap gap-x-4 gap-y-1.5">
                                {step.approvers.map(({ user }) => (
                                    <li key={user.id} className="flex min-w-0 items-center gap-1.5">
                                        <Avatar className="h-6 w-6">
                                            {user.avatar_url && <AvatarImage src={user.avatar_url} alt="" />}
                                            <AvatarFallback className="bg-[var(--accent-primary)] text-[10px] font-semibold text-white">
                                                {getInitials(user.name)}
                                            </AvatarFallback>
                                        </Avatar>
                                        <span className="truncate text-[var(--text-primary)]">{user.name}</span>
                                    </li>
                                ))}
                            </ul>
                        )}
                        {step.accepts_choice && (
                            <div className="space-y-1.5">
                                <p
                                    className={`flex items-start gap-1.5 ${
                                        step.choice_reason !== 'submitter_choice' && left > 0
                                            ? 'text-[var(--warning-fg)]'
                                            : 'text-[var(--text-secondary)]'
                                    }`}
                                >
                                    {step.choice_reason !== 'submitter_choice' && left > 0 && (
                                        <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                                    )}
                                    {reason(step, left)}
                                </p>
                                <div className="flex flex-wrap items-center gap-1.5">
                                    {picked.map((user) => (
                                        <PersonChip
                                            key={user.id}
                                            name={user.name}
                                            onRemove={() => choose(picked.filter((other) => other.id !== user.id))}
                                        />
                                    ))}
                                    <ReviewerPicker
                                        searchUrl={searchUrl}
                                        excludeIds={[
                                            ...step.approvers.map(({ user }) => user.id),
                                            ...picked.map((user) => user.id),
                                            ...notMe,
                                        ]}
                                        onSelect={(user) => choose([...picked, user])}
                                        label={t('approvalPreview.choose')}
                                        accessibleLabel={
                                            preview.steps.length > 1
                                                ? t('approvalReview.inStep', {
                                                      label: t('approvalPreview.choose'),
                                                      number: step.step,
                                                  })
                                                : undefined
                                        }
                                        disabled={disabled || step.approvers.length + picked.length >= MAX_REVIEWERS}
                                        testId={`approver-choose-${step.step}`}
                                    />
                                </div>
                            </div>
                        )}
                    </li>
                );
            })}
        </ol>
    );
}
