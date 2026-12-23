import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vite-plus/test';
import { draftOf } from '@/components/approvals/flow-draft';
import { FlowPicker } from '@/components/approvals/FlowPicker';
import type { ApprovalFlowSettings } from '@/types/approvals';

vi.mock('@/i18n', () => ({
    useTranslation: () => ({
        locale: 'en',
        t: (key: string, params?: Record<string, string | number>) =>
            params ? `${key}(${Object.values(params).join('|')})` : key,
    }),
}));

const options = {
    users: [{ id: 4, name: 'An', email: 'an@example.com', avatar_url: null }],
    groups: [{ id: 7, name: 'Legal' }],
};

function picker(flow: ApprovalFlowSettings['flow'] | null, patch: { error?: string; showProblems?: boolean } = {}) {
    return renderToStaticMarkup(
        <FlowPicker
            subject="space"
            form={{
                draft: flow && draftOf(flow),
                setDraft: vi.fn(),
                options,
                error: patch.error ?? null,
                showProblems: patch.showProblems ?? false,
                reload: vi.fn(),
            }}
        />,
    );
}

describe('FlowPicker', () => {
    it('offers five choices and asks nothing more for a ready-made one', () => {
        const html = picker({ preset: 'team_lead', steps: [] });
        expect(html.match(/type="radio"/g)).toHaveLength(5);
        expect(html).toMatch(/<input[^>]*value="team_lead"[^>]*checked=""|<input[^>]*checked=""[^>]*value="team_lead"/);
        expect(html).not.toContain('data-testid="flow-step"');
    });

    it('asks who and how many for fixed people, without list controls', () => {
        const html = picker({
            preset: 'fixed_approvers',
            steps: [
                {
                    rule: { mode: 'quorum', count: 2 },
                    sources: [
                        { type: 'groups', ids: [7] },
                        { type: 'users', ids: [4, 99] },
                    ],
                },
            ],
        });
        expect(html).toContain('Legal');
        expect(html).toContain('An');
        expect(html).toContain('approvalFlow.missingPerson');
        expect(html).toContain('value="2"');
        expect(html).not.toContain('flow-add-step');
        expect(html).not.toContain('approvalFlow.moveUp');
    });

    it('lets custom steps move and grow up to five', () => {
        const step = { rule: { mode: 'any' as const, count: 1 }, sources: [{ type: 'subject_admins' as const }] };
        const two = picker({ preset: 'custom', steps: [step, step] });
        expect(two).toContain('approvalFlow.moveDown(1)');
        expect(two).toContain('approvalFlow.whoSpaceAdmins');
        expect(two).toContain('flow-add-step');
        expect(picker({ preset: 'custom', steps: [step, step, step, step, step] })).not.toContain('flow-add-step');
    });

    it('marks an unfinished step only after a try to save', () => {
        const flow = { preset: 'custom' as const, steps: [{ rule: { mode: 'all' as const, count: 1 }, sources: [] }] };
        expect(picker(flow)).not.toContain('approvalFlow.problemNobody');
        expect(picker(flow, { showProblems: true })).toContain('approvalFlow.problemNobody');
    });

    it('offers to try again when the settings cannot be read', () => {
        expect(picker(null)).toContain('common.loading');
        expect(picker(null, { error: 'No network' })).toContain('approvalPreview.retry');
    });
});
