import type { ReactNode } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vite-plus/test';
import { DEFAULT_ISSUE_MODE } from '@/hooks/useProjectPreferences';
import type { IssueDetailData } from '../IssueDetailView';
import { IssueDetailView } from '../IssueDetailView';
import { extractIssueDetailData } from '../ProjectIssuePreview';

vi.mock('@inertiajs/react', () => ({
    Link: ({ href, children, ...rest }: { href: string; children: ReactNode } & Record<string, unknown>) => (
        <a href={href} {...rest}>
            {children}
        </a>
    ),
    router: {
        patch: vi.fn(),
        post: vi.fn(),
        delete: vi.fn(),
        reload: vi.fn(),
        visit: vi.fn(),
    },
    usePage: () => ({ props: { auth: null }, version: 'v1' }),
}));

vi.mock('@laravel/echo-react', () => ({
    useEcho: vi.fn(),
}));

vi.mock('@/i18n', () => ({
    useTranslation: () => ({ locale: 'en', t: (key: string) => key }),
}));

vi.mock('@/components/editor/TipTapEditor', () => ({
    TipTapEditor: () => <div data-testid="mock-editor" />,
    TipTapRenderer: ({ fallbackText }: { fallbackText?: string | null }) => <div>{fallbackText}</div>,
}));

vi.mock('@/components/boards/TransitionScreenModal', () => ({
    TransitionScreenModal: () => null,
}));

vi.mock('../ActivityStream', () => ({
    ActivityStream: ({ issueId }: { issueId: number }) => <div data-testid="mock-activity-stream">{issueId}</div>,
}));

vi.mock('../AttachmentLightbox', () => ({
    AttachmentLightbox: ({ attachments }: { attachments: unknown[] }) => (
        <div data-testid="mock-attachments">{attachments.length}</div>
    ),
}));

vi.mock('../ConfluencePagesPanel', () => ({
    ConfluencePagesPanel: () => <div data-testid="mock-confluence" />,
}));

vi.mock('../DevPanel', () => ({
    DevPanel: () => <div data-testid="mock-dev-panel" />,
}));

vi.mock('../IssueChecklistPanel', () => ({
    IssueChecklistPanel: () => <div data-testid="mock-checklist" />,
}));

vi.mock('../IssueCustomFields', () => ({
    IssueCustomFields: () => <div data-testid="mock-custom-fields" />,
}));

vi.mock('../IssueLinksPanel', () => ({
    IssueLinksPanel: ({ links }: { links: unknown[] }) => <div data-testid="mock-links">{links.length}</div>,
}));

vi.mock('../PresenceBar', () => ({
    PresenceBar: () => <div data-testid="mock-presence" />,
}));

vi.mock('../WatchersVotersBar', () => ({
    WatchersVotersBar: () => <div data-testid="mock-watchers-voters" />,
}));

vi.mock('../WorklogModal', () => ({
    WorklogModal: () => null,
}));

vi.mock('@/components/integrations/PluginUiSlotRenderer', () => ({
    PluginIssueActionItems: () => null,
    PluginIssueDetailPanels: () => null,
}));

const detailFixture: IssueDetailData = {
    issue: {
        id: 42,
        organization_id: 1,
        project_id: 3,
        key: 'ACME-42',
        issue_number: 42,
        summary: 'Full Jira detail modal test',
        description_json: null,
        description_text: 'Detailed description',
        description_version: 2,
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
        story_points: 5,
        original_estimate_minutes: 120,
        remaining_estimate_minutes: 60,
        time_spent_minutes: 60,
        start_date: null,
        due_date: null,
        resolved_at: null,
        archived_at: null,
        archived_by: null,
        created_at: '2026-12-17T00:00:00Z',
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
    },
    subtasks: [],
    epicChildren: [],
    comments: [],
    activities: [],
    attachments: [],
    links: [],
    worklogs: [],
    watchers: [],
    voters: [],
    isWatching: false,
    hasVoted: false,
    permissions: {
        canEdit: true,
        canAssign: true,
        canTransition: true,
        canDelete: true,
        canComment: true,
        canWork: true,
        canLink: true,
        canManageWatchers: true,
    },
    metadata: {
        issueTypes: [],
        statuses: [],
        priorities: [],
        resolutions: [],
        labels: [],
        components: [],
        versions: [],
        users: [],
        teams: [],
        projects: [],
        epics: [],
        sprints: [],
        customFields: [],
    },
    availableTransitions: [],
    linkedDocs: [],
};

describe('ProjectIssuePreview defaults and full Jira detail', () => {
    it('defaults project issue viewing mode to modal instead of sidebar', () => {
        expect(DEFAULT_ISSUE_MODE).toBe('modal');
    });

    it('extracts full Issues/Show Inertia props and rejects invalid payloads', () => {
        expect(extractIssueDetailData(null)).toBeNull();
        expect(extractIssueDetailData({ component: 'Projects/Issues', props: {} })).toBeNull();

        const extracted = extractIssueDetailData({
            component: 'Issues/Show',
            props: detailFixture,
        });
        expect(extracted).not.toBeNull();
        expect(extracted?.issue.key).toBe('ACME-42');
        expect(extracted?.permissions.canDelete).toBe(true);
    });

    it('renders full Jira-style detail sections in modal layout', () => {
        const html = renderToStaticMarkup(<IssueDetailView {...detailFixture} layout="modal" />);

        expect(html).toContain('data-layout="modal"');
        expect(html).toContain('ACME-42');
        expect(html).toContain('Full Jira detail modal test');
        expect(html).toContain('href="/browse/ACME-42"');
        expect(html).toContain('data-testid="mock-watchers-voters"');
        expect(html).toContain('data-testid="mock-attachments"');
        expect(html).toContain('data-testid="mock-links"');
        expect(html).toContain('data-testid="mock-activity-stream"');
        expect(html).toContain('data-testid="mock-dev-panel"');
        expect(html).toContain('data-testid="open-worklog-btn"');
    });

    it('renders full detail sections cleanly in sidebar layout', () => {
        const html = renderToStaticMarkup(<IssueDetailView {...detailFixture} layout="sidebar" />);

        expect(html).toContain('data-layout="sidebar"');
        expect(html).toContain('ACME-42');
        expect(html).toContain('data-testid="mock-activity-stream"');
    });

    it('caps visible subtasks at 5 by default and shows toggle button when more than 5 exist', () => {
        const makeSubtask = (n: number) => ({
            id: 100 + n,
            key: `ACME-S${n}`,
            summary: `Subtask item ${n}`,
            issue_type: {
                ...detailFixture.issue.issue_type,
                id: 2,
                slug: 'sub-task',
                hierarchy_level: 0,
                is_subtask: true,
            },
            status: detailFixture.issue.status,
            priority: detailFixture.issue.priority,
            assignee: null,
            story_points: null,
            parent_id: detailFixture.issue.id,
            epic_id: null,
            updated_at: '2026-12-17T00:00:00Z',
        });

        const fiveHtml = renderToStaticMarkup(
            <IssueDetailView {...detailFixture} subtasks={[1, 2, 3, 4, 5].map(makeSubtask)} layout="modal" />,
        );
        expect(fiveHtml).toContain('ACME-S5');
        expect(fiveHtml).not.toContain('data-testid="child-issues-show-all-btn"');

        const sevenHtml = renderToStaticMarkup(
            <IssueDetailView {...detailFixture} subtasks={[1, 2, 3, 4, 5, 6, 7].map(makeSubtask)} layout="modal" />,
        );
        expect(sevenHtml).toContain('ACME-S5');
        expect(sevenHtml).not.toContain('ACME-S6');
        expect(sevenHtml).not.toContain('ACME-S7');
        expect(sevenHtml).toContain('data-testid="child-issues-show-all-btn"');
        expect(sevenHtml).toContain('issues.showMoreSubtasks');
        expect(sevenHtml).toContain('5 / 7');
    });

    it('renders quick-add trigger based on permissions and supports preview headerControls', () => {
        const editableHtml = renderToStaticMarkup(
            <IssueDetailView
                {...detailFixture}
                layout="modal"
                headerControls={<div data-testid="custom-preview-nav" />}
            />,
        );
        expect(editableHtml).toContain('data-testid="issue-quick-add-btn"');
        expect(editableHtml).toContain('data-testid="custom-preview-nav"');

        const readOnlyHtml = renderToStaticMarkup(
            <IssueDetailView
                {...detailFixture}
                permissions={{ ...detailFixture.permissions, canEdit: false, canLink: false, canWork: false }}
                layout="modal"
            />,
        );
        expect(readOnlyHtml).not.toContain('data-testid="issue-quick-add-btn"');
    });

    it('hides Description header when empty and shows collapsible header when non-empty', () => {
        const emptyEditHtml = renderToStaticMarkup(
            <IssueDetailView
                {...detailFixture}
                issue={{
                    ...detailFixture.issue,
                    description_text: '',
                    description_json: { type: 'doc', content: [{ type: 'paragraph' }] },
                }}
                layout="modal"
            />,
        );
        expect(emptyEditHtml).not.toContain('data-testid="description-header"');
        expect(emptyEditHtml).not.toContain('data-testid="description-toggle-btn"');
        expect(emptyEditHtml).toContain('issues.addDescription');

        const emptyReadOnlyHtml = renderToStaticMarkup(
            <IssueDetailView
                {...detailFixture}
                issue={{ ...detailFixture.issue, description_text: null, description_json: null }}
                permissions={{ ...detailFixture.permissions, canEdit: false }}
                layout="modal"
            />,
        );
        expect(emptyReadOnlyHtml).not.toContain('data-testid="description-header"');
        expect(emptyReadOnlyHtml).not.toContain('data-testid="issue-description-view"');

        const filledHtml = renderToStaticMarkup(
            <IssueDetailView
                {...detailFixture}
                issue={{ ...detailFixture.issue, description_text: 'Actual body' }}
                layout="modal"
            />,
        );
        expect(filledHtml).toContain('data-testid="description-header"');
        expect(filledHtml).toContain('data-testid="description-toggle-btn"');
        expect(filledHtml).toContain('aria-expanded="true"');

        const imageOnlyHtml = renderToStaticMarkup(
            <IssueDetailView
                {...detailFixture}
                issue={{
                    ...detailFixture.issue,
                    description_text: '',
                    description_json: {
                        type: 'doc',
                        content: [{ type: 'image', attrs: { src: '/attachments/1' } }],
                    },
                }}
                layout="modal"
            />,
        );
        expect(imageOnlyHtml).toContain('data-testid="description-toggle-btn"');
    });

    it('renders compact status bar with watch and More menu instead of bare header lifecycle buttons', () => {
        const modalHtml = renderToStaticMarkup(
            <IssueDetailView {...detailFixture} issue={{ ...detailFixture.issue, is_flagged: true }} layout="modal" />,
        );
        expect(modalHtml).toContain('data-testid="issue-status-bar"');
        expect(modalHtml).toContain('data-testid="issue-more-btn"');
        expect(modalHtml).toContain('data-testid="issue-flagged-indicator"');
        expect(modalHtml.match(/data-testid="mock-watchers-voters"/g)).toHaveLength(1);
        expect(modalHtml).not.toContain('data-testid="issue-archive-btn"');
        expect(modalHtml).not.toContain('data-testid="delete-issue-btn"');

        const sidebarHtml = renderToStaticMarkup(<IssueDetailView {...detailFixture} layout="sidebar" />);
        expect(sidebarHtml.match(/data-testid="issue-status-bar"/g)).toHaveLength(1);
        expect(sidebarHtml.indexOf('data-testid="issue-status-bar"')).toBeLessThan(
            sidebarHtml.indexOf('data-testid="issue-summary-heading"'),
        );
    });
});
