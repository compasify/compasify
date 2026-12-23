import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vite-plus/test';
import { GovernanceApprovalsPanel } from '@/components/project-tools/GovernanceApprovalsPanel';
import type { ProjectApprovalItem } from '@/types/approvals';

vi.mock('@inertiajs/react', () => ({
    router: { reload: vi.fn() },
    usePage: () => ({ props: { auth: { user: null } } }),
}));

vi.mock('@/i18n', () => ({
    useTranslation: () => ({ locale: 'en', t: (key: string) => key }),
}));

function item(patch: Partial<ProjectApprovalItem> = {}): ProjectApprovalItem {
    return {
        request: {
            id: 1,
            project_id: 2,
            entity_type: 'budget',
            entity_id: 3,
            title: 'Sign off the spend',
            description: null,
            status: 'pending',
            current_stage: 1,
            requester_id: null,
            due_at: null,
            created_at: '2026-12-22T03:00:00Z',
            subject_meta: {
                name: 'Platform budget',
                currency_code: 'USD',
                budget_type: 'capex',
                fiscal_year: 2027,
                planned_labor_cents: 1250000,
                planned_non_labor_cents: 0,
            },
        },
        requested_by: null,
        steps: [],
        events: [],
        can_decide: true,
        can_override: false,
        can_cancel: false,
        can_change_approvers: false,
        hand_over_steps: [],
        has_newer_changes: false,
        ...patch,
    };
}

const panel = (approval: ProjectApprovalItem) =>
    renderToStaticMarkup(
        <GovernanceApprovalsPanel
            projectId={2}
            gates={[]}
            approvals={[approval]}
            canEdit={false}
            canAdminister={false}
            busy={false}
            setBusy={vi.fn()}
        />,
    );

describe('a project approval', () => {
    it('shows the reviewer what was sent', () => {
        const html = panel(item());

        expect(html).toContain('Platform budget');
        expect(html).toContain('USD 12,500.00');
        expect(html).not.toContain('governanceHub.changedSinceSent');
    });

    it('warns when the item changed after it was sent', () => {
        expect(panel(item({ has_newer_changes: true }))).toContain('governanceHub.changedSinceSent');
    });
});
