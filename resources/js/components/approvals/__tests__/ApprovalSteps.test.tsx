import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vite-plus/test';
import { ApprovalDecisionForm } from '@/components/approvals/ApprovalDecisionForm';
import { ApprovalDueDate } from '@/components/approvals/ApprovalDueDate';
import { ApprovalHistory } from '@/components/approvals/ApprovalHistory';
import { ApprovalOutcomeBadge, ApprovalSteps, type ReviewerChanges } from '@/components/approvals/ApprovalSteps';
import type { ApprovalEventDto, ApprovalReviewerDto, ApprovalStepDto } from '@/types/approvals';

vi.mock('@/i18n', () => ({
    useTranslation: () => ({
        locale: 'en',
        t: (key: string, params?: Record<string, string | number>) =>
            params ? `${key}(${Object.values(params).join('|')})` : key,
    }),
}));

function reviewer(id: number, name: string, patch: Partial<ApprovalReviewerDto> = {}): ApprovalReviewerDto {
    return {
        id,
        user_id: id,
        decision: 'pending',
        comment: null,
        decided_at: null,
        user: { id, name } as ApprovalReviewerDto['user'],
        origin: 'assigned',
        picked_by: 'submitter',
        can_remove: false,
        ...patch,
    };
}

function step(reviewers: ApprovalReviewerDto[], patch: Partial<ApprovalStepDto> = {}): ApprovalStepDto {
    return {
        id: 1,
        stage_order: 1,
        name: 'Architecture review',
        rule_mode: 'all',
        quorum_count: 1,
        status: 'pending',
        decided_at: null,
        is_current: true,
        reviewers,
        can_add: false,
        ...patch,
    };
}

const changes: ReviewerChanges = { searchUrl: '/reviewers', busy: false, onAdd: vi.fn(), onRemove: vi.fn() };

describe('ApprovalSteps', () => {
    it('says in words how many people must agree and how many have', () => {
        const html = renderToStaticMarkup(
            <ApprovalSteps
                steps={[
                    step([reviewer(1, 'An', { decision: 'approved' }), reviewer(2, 'Binh'), reviewer(3, 'Chi')], {
                        rule_mode: 'quorum',
                        quorum_count: 2,
                    }),
                ]}
                closed={false}
            />,
        );

        expect(html).toContain('approvalReview.ruleCount(2)');
        expect(html).toContain('approvalReview.progress(1|3)');
        expect(html).not.toContain('quorum');
    });

    it('offers exactly the changes the server says it accepts', () => {
        const html = renderToStaticMarkup(
            <ApprovalSteps
                steps={[
                    step([reviewer(2, 'Binh', { picked_by: 'flow', can_remove: true }), reviewer(3, 'Chi')]),
                    step([reviewer(4, 'Dung')], { id: 2, stage_order: 2, is_current: false, can_add: true }),
                ]}
                closed={false}
                changes={changes}
            />,
        );

        expect(html).toContain('approvalReview.removeReviewer(Binh)');
        expect(html).not.toContain('approvalReview.removeReviewer(Chi)');
        expect(html.match(/approval-add-reviewer/g)).toHaveLength(1);
        expect(html).toContain('aria-label="approvalReview.inStep(approvalReview.addReviewer|2)"');
    });

    it('keeps a closed request unchangeable', () => {
        const closed = renderToStaticMarkup(
            <ApprovalSteps steps={[step([reviewer(1, 'An'), reviewer(2, 'Binh')])]} closed changes={changes} />,
        );

        expect(closed).not.toContain('approvalReview.removeReviewer');
        expect(closed).not.toContain('approval-add-reviewer');
        expect(closed).toContain('approvalReview.decisionNoAnswer');
    });

    it('labels an answer given in place of the reviewers', () => {
        const html = renderToStaticMarkup(
            <ApprovalSteps
                steps={[step([reviewer(9, 'Admin', { decision: 'approved', origin: 'override' })])]}
                closed
            />,
        );

        expect(html).toContain('approvalReview.onBehalf');
    });
});

describe('ApprovalDecisionForm', () => {
    const form = (canDecide: boolean, canOverride: boolean, allowReject = false) =>
        renderToStaticMarkup(
            <ApprovalDecisionForm
                canDecide={canDecide}
                canOverride={canOverride}
                allowReject={allowReject}
                busy={false}
                onDecide={() => Promise.resolve(true)}
            />,
        );

    it('never mixes a reviewer answer with an answer on their behalf', () => {
        const reviewing = form(true, false);
        const administering = form(false, true);

        expect(reviewing).toContain('data-testid="approval-approved"');
        expect(reviewing).not.toContain('approval-on-behalf');
        expect(reviewing).not.toContain('approval-rejected');
        expect(administering).toContain('data-testid="approval-on-behalf-approved"');
        expect(administering).not.toContain('data-testid="approval-approved"');
        expect(administering).toContain('approvalReview.onBehalfHint');
        expect(form(true, false, true)).toContain('data-testid="approval-rejected"');
    });

    it('shows nothing to someone who cannot answer', () => {
        expect(form(false, false)).toBe('');
    });
});

describe('Handing a review over', () => {
    const form = (canDecide: boolean, from: number[]) =>
        renderToStaticMarkup(
            <ApprovalDecisionForm
                canDecide={canDecide}
                canOverride={false}
                handOver={{
                    steps: [step([reviewer(1, 'An')]), step([reviewer(1, 'An')], { id: 2, stage_order: 2 })],
                    from,
                    searchUrl: '/reviewers',
                    requesterId: 9,
                    onHandOver: () => Promise.resolve(true),
                }}
                busy={false}
                onDecide={() => Promise.resolve(true)}
            />,
        );

    it('sits in a menu beside the answer, and only while there is something to pass on', () => {
        expect(form(true, [1])).toContain('data-testid="approval-more"');
        expect(form(true, [])).not.toContain('approval-more');
        expect(form(false, [])).toBe('');
    });

    it('is offered for a later step without offering an answer', () => {
        const html = form(false, [2]);

        expect(html).toContain('data-testid="approval-hand-over"');
        expect(html).toContain('approvalReview.laterStepHint');
        expect(html).not.toContain('approval-approved');
    });

    it('shows who a review came from and counts only its new owner', () => {
        const html = renderToStaticMarkup(
            <ApprovalSteps
                steps={[
                    step([
                        reviewer(1, 'An', { decision: 'handed_over' }),
                        reviewer(2, 'Binh', { handed_over_from: { id: 1, name: 'An' } as ApprovalReviewerDto['user'] }),
                    ]),
                ]}
                closed={false}
            />,
        );

        expect(html).toContain('approvalReview.receivedFrom(An)');
        expect(html).toContain('approvalReview.progress(0|1)');
    });
});

describe('ApprovalDueDate', () => {
    const due = (dueAt: string | null, open: boolean, editable = false) =>
        renderToStaticMarkup(
            <ApprovalDueDate dueAt={dueAt} open={open} busy={false} onChange={editable ? vi.fn() : undefined} />,
        );

    it('labels a late request only while it is open', () => {
        expect(due('2020-01-01T00:00:00Z', true)).toContain('approvalInbox.overdue');
        expect(due('2020-01-01T00:00:00Z', false)).toContain('approvalInbox.due(');
        expect(due('2999-01-01T00:00:00Z', true)).toContain('approvalInbox.due(');
    });

    it('can be changed only by someone the server lets, while the request is open', () => {
        expect(due(null, true)).toBe('');
        expect(due(null, true, true)).toContain('approvalReview.addDue');
        expect(due('2999-01-01T00:00:00Z', true, true)).toContain('approvalReview.changeDue');
        expect(due('2999-01-01T00:00:00Z', false, true)).not.toContain('approval-change-due');
    });
});

describe('ApprovalHistory', () => {
    const event = (id: number, kind: string, payload: Record<string, unknown>): ApprovalEventDto => ({
        id,
        kind,
        stage_id: 1,
        actor_id: 9,
        actor: { id: 9, name: 'Admin' } as ApprovalEventDto['actor'],
        payload,
        created_at: '2026-12-22T03:00:00Z',
    });

    it('tells a decision on behalf apart and names changed reviewers', () => {
        const html = renderToStaticMarkup(
            <ApprovalHistory
                steps={[step([reviewer(2, 'Binh', { decision: 'removed' }), reviewer(3, 'Chi')])]}
                events={[
                    event(1, 'overridden', { verdict: 'approved', comment: 'Release is today' }),
                    event(2, 'approvers_changed', { added: [3], removed: [2] }),
                ]}
            />,
        );

        expect(html).toContain('approvalReview.eventApprovedOnBehalf(Admin)');
        expect(html).toContain('Release is today');
        expect(html).toContain('approvalReview.eventAdded(Admin|Chi)');
        expect(html).toContain('approvalReview.eventRemoved(Admin|Binh)');
    });

    it('names both sides of a handover', () => {
        const html = renderToStaticMarkup(
            <ApprovalHistory
                steps={[step([reviewer(3, 'Chi')])]}
                events={[
                    event(1, 'handed_over', { to: 3, comment: 'On leave' }),
                    event(2, 'due_changed', { due_at: null }),
                    event(3, 'reminded', { reviewer_ids: [3] }),
                ]}
            />,
        );

        expect(html).toContain('approvalReview.eventHandedOver(Admin|Chi)');
        expect(html).toContain('On leave');
        expect(html).toContain('approvalReview.eventDueCleared(Admin)');
        expect(html).toContain('approvalReview.eventReminded(Chi)');
    });
});

describe('ApprovalOutcomeBadge', () => {
    it('does not call a lapsed approval approved', () => {
        const html = renderToStaticMarkup(<ApprovalOutcomeBadge outcome="approved" invalidated />);

        expect(html).toContain('approvalReview.outcomeInvalidated');
        expect(html).not.toContain('approvalReview.outcomeApproved');
    });
});
