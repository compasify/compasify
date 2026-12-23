import { describe, expect, it } from 'vite-plus/test';
import { draftOf, isReady, newStep, payloadOf, stepProblem, withPreset } from '@/components/approvals/flow-draft';
import type { ApprovalFlowStep } from '@/types/approvals';

const people: ApprovalFlowStep = {
    name: 'Step 1',
    rule: { mode: 'quorum', count: 2 },
    sources: [{ type: 'submitter_team_lead' }, { type: 'users', ids: [4, 5] }],
};

describe('flow drafts', () => {
    it('sends only the name of a ready-made flow', () => {
        const draft = draftOf({ preset: 'submitter_choice', steps: [] });
        expect(payloadOf(withPreset(draft, 'team_lead'))).toEqual({ preset: 'team_lead' });
    });

    it('starts Custom from the flow in use', () => {
        const steps = withPreset(
            withPreset(draftOf({ preset: 'team_lead', steps: [] }), 'team_lead_then_admins'),
            'custom',
        );
        expect(payloadOf(steps).steps).toEqual([
            { name: 'Team lead', rule: { mode: 'any', count: 1 }, sources: [{ type: 'submitter_team_lead' }] },
            { name: 'Administrator', rule: { mode: 'any', count: 1 }, sources: [{ type: 'subject_admins' }] },
        ]);
    });

    it('keeps the named people when going from Custom to fixed people', () => {
        const fixed = withPreset(draftOf({ preset: 'custom', steps: [people] }), 'fixed_approvers');
        expect(payloadOf(fixed).steps).toEqual([
            { name: undefined, rule: people.rule, sources: [{ type: 'users', ids: [4, 5] }] },
        ]);
    });

    it('keeps a name someone gave a step, and lets the server number the others', () => {
        const draft = draftOf({ preset: 'custom', steps: [{ ...people, name: 'Legal' }, people] });
        expect(payloadOf(draft).steps?.map((step) => step.name)).toEqual(['Legal', undefined]);
    });

    it('finds the steps that cannot work', () => {
        const users = (count: number, ids: number[]) =>
            newStep({ rule: { mode: 'quorum', count }, sources: [{ type: 'users', ids }] });
        expect(stepProblem(newStep())).toBe('nobody');
        expect(stepProblem(users(0, [1]))).toBe('no_count');
        expect(stepProblem(users(2, [1]))).toBe('too_few');
        expect(stepProblem(users(2, [1, 2]))).toBeNull();
        expect(isReady({ preset: 'custom', steps: [users(2, [1, 2]), newStep()] })).toBe(false);
        expect(isReady({ preset: 'team_lead', steps: [newStep()] })).toBe(true);
    });
});
