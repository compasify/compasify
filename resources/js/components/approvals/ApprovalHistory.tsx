import { useTranslation } from '@/i18n';
import type { ApprovalEventDto, ApprovalStepDto } from '@/types/approvals';

/** What happened to one request, oldest first. */
export function ApprovalHistory({ events, steps }: { events: ApprovalEventDto[]; steps: ApprovalStepDto[] }) {
    const { t, locale } = useTranslation();
    const names = new Map(
        steps
            .flatMap((step) => step.reviewers)
            .map((row) => [row.user_id, row.user?.name ?? `#${row.user_id}`] as const),
    );
    const people = (ids: unknown) =>
        Array.isArray(ids) ? ids.map((id) => names.get(Number(id)) ?? `#${id}`).join(', ') : '';
    const outcomes: Record<string, string> = {
        approved: t('approvalReview.outcomeApproved'),
        changes_requested: t('approvalReview.outcomeChangesRequested'),
        rejected: t('approvalReview.outcomeRejected'),
    };

    const lines = (event: ApprovalEventDto): string[] => {
        const name = event.actor?.name ?? t('approvalReview.someone');
        const payload = event.payload ?? {};
        const text = (value: unknown) => (typeof value === 'string' ? value : '');
        const verdict = text(payload.verdict);
        switch (event.kind) {
            case 'submitted':
                return [t('approvalReview.eventSubmitted', { name })];
            case 'decided':
                if (verdict === 'approved') return [t('approvalReview.eventApproved', { name })];
                if (verdict === 'rejected') return [t('approvalReview.eventRejected', { name })];
                return [t('approvalReview.eventChanges', { name })];
            case 'overridden':
                if (verdict === 'approved') return [t('approvalReview.eventApprovedOnBehalf', { name })];
                if (verdict === 'rejected') return [t('approvalReview.eventRejectedOnBehalf', { name })];
                return [t('approvalReview.eventChangesOnBehalf', { name })];
            case 'stage_advanced':
                return [t('approvalReview.eventNextStep')];
            case 'finished':
                return [t('approvalReview.eventFinished', { outcome: outcomes[text(payload.outcome)] ?? '' })];
            case 'cancelled':
                return [t('approvalReview.eventCancelled', { name })];
            case 'superseded':
                return [t('approvalReview.eventSuperseded')];
            case 'invalidated':
                return [t('approvalReview.eventInvalidated')];
            case 'approvers_changed': {
                const added = people(payload.added);
                const removed = people(payload.removed);
                return [
                    ...(added ? [t('approvalReview.eventAdded', { name, people: added })] : []),
                    ...(removed ? [t('approvalReview.eventRemoved', { name, people: removed })] : []),
                ];
            }
            case 'handed_over':
                return [t('approvalReview.eventHandedOver', { name, person: people([payload.to]) })];
            case 'due_changed': {
                const due = text(payload.due_at);
                return [
                    due
                        ? t('approvalReview.eventDueChanged', {
                              name,
                              date: new Date(due).toLocaleDateString(locale === 'vi' ? 'vi-VN' : 'en-US', {
                                  dateStyle: 'medium',
                              }),
                          })
                        : t('approvalReview.eventDueCleared', { name }),
                ];
            }
            case 'reminded':
                return [t('approvalReview.eventReminded', { people: people(payload.reviewer_ids) })];
            case 'auto_transition_failed':
                return [t('approvalReview.eventTransitionFailed', { reason: text(payload.reason) })];
            case 'migrated':
                return [t('approvalReview.eventMigrated')];
            default:
                return [t('approvalReview.eventOther')];
        }
    };

    return (
        <ul className="space-y-1.5 border-l border-[var(--border-default)] pl-3 text-xs" data-testid="approval-history">
            {events.map((event) => (
                <li key={event.id} className="min-w-0 wrap-anywhere">
                    {lines(event).map((line) => (
                        <p key={line} className="text-[var(--text-primary)]">
                            {line}
                        </p>
                    ))}
                    {typeof event.payload?.comment === 'string' && event.payload.comment && (
                        <p className="text-[var(--text-secondary)]">{event.payload.comment}</p>
                    )}
                    <time dateTime={event.created_at} className="text-[11px] text-[var(--text-muted)]">
                        {new Date(event.created_at).toLocaleString(locale === 'vi' ? 'vi-VN' : 'en-US', {
                            dateStyle: 'medium',
                            timeStyle: 'short',
                        })}
                    </time>
                </li>
            ))}
        </ul>
    );
}
