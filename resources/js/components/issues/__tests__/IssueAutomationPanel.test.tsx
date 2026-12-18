import type { ReactNode } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vite-plus/test';
import { TooltipProvider } from '@/components/ui/tooltip';
import { AUTOMATION_TEMPLATES, findAutomationTemplate } from '@/lib/automationTemplates';
import { DEFAULT_SIDEBAR_CARD_ORDER, normalizeSidebarCardOrder } from '@/lib/issueLayout';
import type { IssueDetailDto } from '@/types/issue';
import { IssueAutomationPanel } from '../IssueAutomationPanel';

vi.mock('@inertiajs/react', () => ({
    Link: ({ href, children, ...rest }: { href: string; children: ReactNode } & Record<string, unknown>) => (
        <a href={href} {...rest}>
            {children}
        </a>
    ),
}));

vi.mock('@/i18n', () => ({
    useTranslation: () => ({ locale: 'en', t: (key: string) => key }),
}));

const issueFixture: IssueDetailDto = {
    id: 42,
    organization_id: 1,
    project_id: 3,
    key: 'ACME-42',
    issue_number: 42,
    summary: 'Weekly release checklist',
    description_json: null,
    description_text: '',
    description_version: 1,
    issue_type_id: 1,
    status_id: 1,
    priority_id: 1,
    resolution_id: null,
    assignee_id: null,
    team_id: null,
    reporter_id: 1,
    parent_id: null,
    epic_id: null,
    sprint_id: null,
    story_points: null,
    original_estimate_minutes: null,
    remaining_estimate_minutes: null,
    time_spent_minutes: 0,
    start_date: null,
    due_date: null,
    resolved_at: null,
    archived_at: null,
    archived_by: null,
    created_at: '2026-12-10T00:00:00Z',
    updated_at: '2026-12-17T00:00:00Z',
    project: {
        id: 3,
        organization_id: 1,
        key: 'ACME',
        name: 'ACME',
        description: null,
        template: 'scrum',
        lead_id: 1,
        default_assignee: 'unassigned',
        avatar_color: '#2563eb',
        permission_scheme_id: 1,
        category_id: null,
        notification_scheme_id: null,
        issue_counter: 42,
        archived_at: null,
    },
    issue_type: {
        id: 1,
        organization_id: 1,
        name: 'Task',
        slug: 'task',
        icon: 'check-square',
        color: '#2563eb',
        description: null,
        hierarchy_level: 1,
        is_subtask: false,
        is_system: true,
    },
    status: {
        id: 1,
        organization_id: 1,
        name: 'To Do',
        slug: 'to-do',
        category: 'to_do',
        description: null,
        is_system: true,
    },
    priority: {
        id: 1,
        organization_id: 1,
        name: 'Medium',
        slug: 'medium',
        icon: 'equal',
        color: '#f59e0b',
        rank: 2,
        is_default: true,
    },
    resolution: null,
    assignee: null,
    team: null,
    reporter: {
        id: 1,
        name: 'Alice',
        email: 'alice@example.com',
        avatar_url: null,
        job_title: null,
        department: null,
        timezone: 'UTC',
        locale: 'en',
        theme: 'system',
        email_verified_at: null,
        active_organization_id: 1,
        has_password: true,
        provider: null,
    },
    parent: null,
    epic: null,
    sprint: null,
    labels: [],
    components: [],
    fix_versions: [],
    affects_versions: [],
};

describe('IssueAutomationPanel, automationTemplates, and sidebar card order', () => {
    it('provides valid manual and event templates that resolve by id', () => {
        const manualTemplates = AUTOMATION_TEMPLATES.filter((tpl) => tpl.category === 'manual');
        expect(manualTemplates.length).toBeGreaterThanOrEqual(3);
        for (const tpl of manualTemplates) {
            expect(tpl.triggerType).toBe('manual_button');
            expect(tpl.triggerConfig?.placement).toBe('issue_card');
            expect(tpl.actions.length).toBeGreaterThan(0);
        }
        expect(findAutomationTemplate('manual-create-qa-subtask')?.triggerType).toBe('manual_button');
        expect(findAutomationTemplate('non-existent')).toBeNull();
    });

    it('normalizes sidebar card order preserving custom positions and appending missing defaults', () => {
        expect(normalizeSidebarCardOrder(['automation', 'details', 'unknown_card', 'automation'])).toEqual([
            'automation',
            'details',
            'development',
            'time_tracking',
            'confluence',
            'linked_docs',
        ]);
        expect(normalizeSidebarCardOrder(null)).toEqual([...DEFAULT_SIDEBAR_CARD_ORDER]);
    });

    it('renders Jira-style Automation card with guide, manual builder link, templates link, recent runs, and set-to-recur', () => {
        const adminHtml = renderToStaticMarkup(
            <TooltipProvider>
                <IssueAutomationPanel issue={issueFixture} canAdminister canCreateIssues defaultExpanded />
            </TooltipProvider>,
        );

        expect(adminHtml).toContain('data-testid="automation-panel-toggle-btn"');
        expect(adminHtml).toContain('data-testid="issue-automation-empty-state"');
        expect(adminHtml).toContain('href="/projects/3/automation/builder?trigger=manual_button"');
        expect(adminHtml).toContain('href="/projects/3/settings?section=automation&amp;tab=templates"');
        expect(adminHtml).toContain('data-testid="automation-recent-runs-btn"');
        expect(adminHtml).toContain('data-testid="issue-set-to-recur-btn"');
        expect(adminHtml).toContain('href="/projects/3/automation/builder"');

        // Non-admin should still see Recent runs & Set to recur, without admin create links
        const memberHtml = renderToStaticMarkup(
            <TooltipProvider>
                <IssueAutomationPanel issue={issueFixture} canAdminister={false} canCreateIssues defaultExpanded />
            </TooltipProvider>,
        );
        expect(memberHtml).toContain('data-testid="automation-recent-runs-btn"');
        expect(memberHtml).toContain('data-testid="issue-set-to-recur-btn"');
        expect(memberHtml).not.toContain('data-testid="empty-state-create-automation-btn"');
        expect(memberHtml).not.toContain('data-testid="issue-create-automation-link"');
    });
});
