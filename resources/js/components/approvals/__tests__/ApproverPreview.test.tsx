import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vite-plus/test';
import { ApproverPreview } from '@/components/approvals/ApproverPreview';
import {
    changedPreview,
    choicesFrom,
    choicesOf,
    fittingChoices,
    isComplete,
} from '@/components/approvals/useApproverPreview';
import { waitingIn } from '@/components/approvals/useWaitingApprovals';
import type {
    ApprovalReviewerDto,
    ApprovalStepDto,
    ApproverChoices,
    ApproverPreviewDto,
    ApproverPreviewStep,
} from '@/types/approvals';
import type { UserSummary } from '@/types/auth';

vi.mock('@/i18n', () => ({
    useTranslation: () => ({
        locale: 'en',
        t: (key: string, params?: Record<string, string | number>) =>
            params ? `${key}(${Object.values(params).join('|')})` : key,
    }),
}));

const person = (id: number, name: string) =>
    ({ id, name, email: `${id}@example.com`, avatar_url: null }) as UserSummary;
const [an, binh, chi] = [person(1, 'An'), person(2, 'Binh'), person(3, 'Chi')];

function step(number: number, found: UserSummary[], patch: Partial<ApproverPreviewStep> = {}): ApproverPreviewStep {
    return {
        step: number,
        name: `Step ${number}`,
        rule: { mode: 'any', count: 1 },
        approvers: found.map((user) => ({ user, picked_by: 'flow' })),
        required_by_flow: true,
        accepts_choice: false,
        choice_reason: null,
        missing: 0,
        ...patch,
    };
}

const noLead = (number: number) =>
    step(number, [], { name: 'Team lead', accepts_choice: true, choice_reason: 'no_team_lead', missing: 1 });
const previewOf = (...steps: ApproverPreviewStep[]): ApproverPreviewDto => ({
    configured: true,
    steps,
    preview_token: 'shown',
});

const render = (preview: ApproverPreviewDto, choices: ApproverChoices = {}) =>
    renderToStaticMarkup(
        <ApproverPreview
            preview={preview}
            choices={choices}
            onChoose={vi.fn()}
            searchUrl="/reviewers"
            currentUserId={9}
        />,
    );

describe('ApproverPreview', () => {
    it('names everyone who will be asked, step by step', () => {
        const html = render(previewOf(step(1, [an]), step(2, [binh, chi], { rule: { mode: 'quorum', count: 2 } })));
        for (const name of ['An', 'Binh', 'Chi']) expect(html).toContain(name);
        expect(html).toContain('approvalReview.stepNumber(2)');
        expect(html).toContain('approvalReview.ruleCount(2)');
        expect(html).not.toContain('approver-choose');
    });

    it('says why a step needs someone and fills it in place', () => {
        const preview = previewOf(noLead(1), step(2, [an]));
        const html = render(preview);
        expect(html).toContain('approvalPreview.noTeamLead');
        expect(html).toContain('approver-choose-1');
        expect(html).not.toContain('approver-choose-2');
        expect(render(preview, { 1: [binh] })).toContain('Binh');
    });

    it('tells a team lead why someone else has to approve, and names the step for screen readers', () => {
        const lead: ApproverPreviewStep = { ...noLead(2), choice_reason: 'submitter_is_team_lead' };
        const html = render(previewOf(step(1, [an]), lead));
        expect(html).toContain('approvalPreview.youAreTeamLead');
        expect(html).toContain('aria-label="approvalReview.inStep(approvalPreview.choose|2)"');
    });

    it('counts how many people are still missing', () => {
        const short = step(1, [an], {
            rule: { mode: 'quorum', count: 3 },
            accepts_choice: true,
            choice_reason: 'not_enough_approvers',
            missing: 2,
        });
        expect(render(previewOf(short), { 1: [binh] })).toContain('approvalPreview.needMore(1)');
        expect(render(previewOf(short), { 1: [binh, chi] })).toContain('approvalPreview.enough');
        expect(isComplete(previewOf(short), { 1: [binh] })).toBe(false);
        expect(isComplete(previewOf(short), { 1: [binh, chi] })).toBe(true);
    });
});

describe('a refusal because the approvers changed', () => {
    it('is told apart from other conflicts', () => {
        const preview = previewOf(noLead(1));
        expect(changedPreview(409, { message: 'Changed', preview })).toBe(preview);
        expect(changedPreview(409, { message: 'Snapshot in progress' })).toBeNull();
        expect(changedPreview(422, { preview })).toBeNull();
    });

    it('keeps the picks that still fit', () => {
        const next = previewOf(noLead(1), step(2, [an]), {
            ...noLead(3),
            approvers: [{ user: chi, picked_by: 'flow' }],
        });
        expect(fittingChoices(next, { 1: [binh], 2: [binh], 3: [chi, binh] })).toEqual({ 1: [binh], 3: [binh] });
    });
});

describe('a flow that starts to apply while the form is open', () => {
    it('receives the people picked before, where it leaves the choice to the sender', () => {
        const next = previewOf(
            step(1, [an]),
            step(2, [], { accepts_choice: true, choice_reason: 'submitter_choice', required_by_flow: false }),
            step(3, [an], { accepts_choice: true, choice_reason: 'submitter_choice' }),
        );
        expect(choicesOf([an, binh], next, binh.id)).toEqual({ 2: [an, binh] });
        expect(choicesOf([binh], next, null)).toEqual({ 2: [binh], 3: [binh] });
    });
});

describe('the number of waiting approvals', () => {
    it('is never the one of another organization', () => {
        expect(waitingIn(1, { organizationId: 1, count: 4 })).toBe(4);
        expect(waitingIn(2, { organizationId: 1, count: 4 })).toBe(0);
        expect(waitingIn(null, null)).toBe(0);
    });
});

describe('sending again', () => {
    const row = (user: UserSummary, patch: Partial<ApprovalReviewerDto> = {}) =>
        ({
            id: user.id,
            user_id: user.id,
            user,
            decision: 'pending',
            origin: 'assigned',
            picked_by: 'submitter',
            ...patch,
        }) as ApprovalReviewerDto;
    const sent = (...reviewers: ApprovalReviewerDto[]) => ({ reviewers }) as ApprovalStepDto;

    it('offers the earlier picks for the same steps of the flow', () => {
        const preview = previewOf(noLead(1), step(2, [chi]));
        const steps = [
            sent(row(chi)),
            sent(row(an), row(binh, { decision: 'removed' }), row(chi, { origin: 'override' })),
            sent(row(chi, { picked_by: 'flow' })),
        ];
        expect(choicesFrom(steps, preview, null)).toEqual({ 1: [an] });
        expect(choicesFrom(steps, preview, an.id)).toEqual({});
    });
});
