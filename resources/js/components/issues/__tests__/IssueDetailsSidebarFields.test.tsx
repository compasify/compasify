import type { ReactNode } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vite-plus/test';
import { TooltipProvider } from '@/components/ui/tooltip';
import { isIssueDueDateOverdue, resolveEffectiveIssueLayout, resolveProjectIssueLayout } from '@/lib/issueLayout';
import type { UserSummary } from '@/types/auth';
import type { IssueDetailDto, IssueMetadata, IssuePermissions } from '@/types/issue';
import { IssueDetailsSidebarFields } from '../IssueDetailsSidebarFields';

vi.mock('@inertiajs/react', () => ({
    Link: ({ href, children, ...rest }: { href: string; children: ReactNode } & Record<string, unknown>) => (
        <a href={href} {...rest}>
            {children}
        </a>
    ),
    router: {
        post: vi.fn(),
        delete: vi.fn(),
    },
}));

vi.mock('@/i18n', () => ({
    useTranslation: () => ({ locale: 'en', t: (key: string) => key }),
}));

const reporter: UserSummary = {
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
};

const baseIssue: IssueDetailDto = {
    id: 42,
    organization_id: 1,
    project_id: 3,
    key: 'ACME-42',
    issue_number: 42,
    summary: 'Sidebar test issue',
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
    due_date: '2025-01-10',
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
        name: 'In Progress',
        slug: 'in-progress',
        category: 'in_progress',
        description: null,
        is_system: true,
    },
    priority: {
        id: 1,
        organization_id: 1,
        name: 'High',
        slug: 'high',
        icon: 'arrow-up',
        color: '#ef4444',
        rank: 1,
        is_default: false,
    },
    resolution: null,
    assignee: null,
    team: null,
    reporter,
    parent: null,
    epic: null,
    sprint: null,
    labels: [],
    components: [],
    fix_versions: [],
    affects_versions: [],
};

const basePermissions: IssuePermissions = {
    canEdit: true,
    canAssign: true,
    canTransition: true,
    canDelete: true,
    canComment: true,
    canWork: true,
    canLink: true,
    canManageWatchers: true,
    canAdminister: true,
};

const baseMetadata: IssueMetadata = {
    issueTypes: [baseIssue.issue_type],
    statuses: [baseIssue.status],
    priorities: [baseIssue.priority],
    resolutions: [],
    labels: [],
    components: [{ id: 10, project_id: 3, name: 'Backend', description: null, lead_id: null }],
    versions: [{ id: 20, project_id: 3, name: 'v1.0', description: null, status: 'unreleased' }],
    users: [reporter],
    teams: [],
    projects: [baseIssue.project],
    epics: [],
    sprints: [],
    customFields: [],
};

describe('issueLayout resolution & Jira-style Details sidebar', () => {
    it('resolves project work_type_settings with legacy parent alias and ignores non-details keys', () => {
        const layout = resolveProjectIssueLayout(
            {
                '1': {
                    context_fields: ['status', 'assignee', 'parent', 'due_date'],
                    hidden_fields: ['reporter', 'components'],
                },
            },
            1,
        );
        expect(layout.adminPinned).toEqual(['assignee', 'epic', 'due_date']);
        expect(layout.hideWhenEmpty).toEqual(['reporter', 'components']);
    });

    it('merges personal pins and custom order while preserving admin-pinned immutability', () => {
        const projectLayout = {
            adminPinned: ['assignee', 'priority', 'due_date'],
            hideWhenEmpty: ['reporter', 'components'],
        };
        const effective = resolveEffectiveIssueLayout(
            projectLayout,
            {
                pinnedFields: ['reporter'],
                pinnedOrder: ['due_date', 'reporter', 'assignee'],
            },
            ['assignee', 'priority', 'due_date', 'reporter', 'components'],
        );

        expect(effective.pinned.map((f) => f.key)).toEqual(['due_date', 'reporter', 'assignee', 'priority']);
        expect(effective.pinned.find((f) => f.key === 'assignee')?.pinnedByAdmin).toBe(true);
        expect(effective.pinned.find((f) => f.key === 'reporter')?.pinnedByAdmin).toBe(false);
        expect(effective.unpinned.map((f) => f.key)).toEqual(['components']);
    });

    it('detects overdue due_date only for non-done statuses', () => {
        const now = new Date(2026, 11, 18); // Dec 18, 2026
        expect(isIssueDueDateOverdue('2026-12-15', 'in_progress', now)).toBe(true);
        expect(isIssueDueDateOverdue('2026-12-15', 'to_do', now)).toBe(true);
        expect(isIssueDueDateOverdue('2026-12-15', 'done', now)).toBe(false);
        expect(isIssueDueDateOverdue('2026-12-18', 'in_progress', now)).toBe(false);
        expect(isIssueDueDateOverdue('2026-12-25', 'in_progress', now)).toBe(false);
    });

    it('renders pinned fields above divider, populated reporter below divider, overdue pill, and show-more button', () => {
        const html = renderToStaticMarkup(
            <TooltipProvider>
                <IssueDetailsSidebarFields
                    issue={baseIssue}
                    permissions={basePermissions}
                    metadata={baseMetadata}
                    currentUserId={1}
                    canAssignToMe
                    isEpic={false}
                    isSubtask={false}
                    patchIssue={vi.fn()}
                    toggleRelation={vi.fn()}
                    onCustomFieldsSaved={vi.fn()}
                />
            </TooltipProvider>,
        );

        expect(html).toContain('data-testid="details-pinned-fields"');
        expect(html).toContain('data-testid="details-pinned-divider"');
        expect(html).toContain('data-testid="details-unpinned-fields"');
        expect(html).toContain(
            'data-testid="details-field-row-assignee" data-pinned="true" data-pinned-by-admin="true"',
        );
        expect(html).toContain(
            'data-testid="details-field-row-reporter" data-pinned="false" data-pinned-by-admin="false"',
        );
        expect(html).toContain('data-testid="assign-to-me-btn"');
        expect(html).toContain('data-testid="issue-due-date-overdue"');
        expect(html).toContain('data-testid="details-toggle-empty-fields-btn"');

        // Done issue should not show overdue warning badge
        const doneHtml = renderToStaticMarkup(
            <TooltipProvider>
                <IssueDetailsSidebarFields
                    issue={{ ...baseIssue, status: { ...baseIssue.status, category: 'done' } }}
                    permissions={basePermissions}
                    metadata={baseMetadata}
                    currentUserId={1}
                    canAssignToMe={false}
                    isEpic={false}
                    isSubtask={false}
                    patchIssue={vi.fn()}
                    toggleRelation={vi.fn()}
                    onCustomFieldsSaved={vi.fn()}
                />
            </TooltipProvider>,
        );
        expect(doneHtml).not.toContain('data-testid="issue-due-date-overdue"');
    });
});
