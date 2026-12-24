import type { ReactNode } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vite-plus/test';
import { DEFAULT_ISSUE_MODE } from '@/hooks/useProjectPreferences';
import type { IssueDetailData } from '../IssueDetailView';
import { IssueDetailView } from '../IssueDetailView';
import {
    extractIssueDetailData,
    selectedIssueFromUrl,
    shouldPreventIssueDialogEscape,
    urlWithSelectedIssue,
} from '../ProjectIssuePreview';

let mockPageProps: Record<string, unknown> = { auth: null };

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
    usePage: () => ({ props: mockPageProps, version: 'v1' }),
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
        expect(filledHtml).not.toContain('data-testid="edit-description-btn"');
        expect(filledHtml).not.toContain('(v2)');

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

    it('pins both summary and status bars flush at the top without negative top margin offsets in modal layout', () => {
        const modalHtml = renderToStaticMarkup(<IssueDetailView {...detailFixture} layout="modal" />);
        const summaryBarMatch = modalHtml.match(/<div[^>]*data-testid="issue-summary-bar"[^>]*>/);
        const statusBarMatch = modalHtml.match(/<div[^>]*data-testid="issue-status-bar"[^>]*>/);

        expect(summaryBarMatch?.[0]).toContain('sticky top-0');
        expect(summaryBarMatch?.[0]).toContain('shrink-0');
        expect(statusBarMatch?.[0]).toContain('sticky top-0');
        expect(statusBarMatch?.[0]).toContain('shrink-0');
        expect(statusBarMatch?.[0]).not.toContain('-mt-5');
        expect(statusBarMatch?.[0]).not.toContain('-mx-5');
    });

    it('hides empty optional sections until populated and renders collapsible Details card', () => {
        const emptyHtml = renderToStaticMarkup(
            <IssueDetailView {...detailFixture} checklistItems={[]} layout="modal" />,
        );
        expect(emptyHtml).toContain('data-testid="details-toggle-btn"');
        expect(emptyHtml).toContain('data-testid="issue-attachments-section" data-empty-hidden="true"');
        expect(emptyHtml).toContain('data-testid="issue-links-section" data-empty-hidden="true"');
        expect(emptyHtml).toContain('data-testid="issue-checklist-section" data-empty-hidden="true"');
        expect(emptyHtml).not.toContain('data-testid="issue-subtasks-section"');
        expect(emptyHtml).toContain('data-issue-print-root=""');

        const populatedHtml = renderToStaticMarkup(
            <IssueDetailView
                {...detailFixture}
                attachments={[
                    {
                        id: 1,
                        filename: 'spec.png',
                        mime_type: 'image/png',
                        size_bytes: 1200,
                        uploader: detailFixture.issue.reporter,
                        url: '/attachments/1',
                        download_url: '/attachments/1/download',
                        created_at: '2026-12-17T00:00:00Z',
                    },
                ]}
                checklistItems={[
                    {
                        id: 1,
                        issue_id: detailFixture.issue.id,
                        title: 'Check edge cases',
                        is_completed: false,
                        position: 0,
                        assignee_id: null,
                        assignee: null,
                        converted_issue_id: null,
                        converted_issue: null,
                        created_at: '2026-12-17T00:00:00Z',
                        updated_at: '2026-12-17T00:00:00Z',
                    },
                ]}
                layout="modal"
            />,
        );
        expect(populatedHtml).not.toContain('data-testid="issue-attachments-section" data-empty-hidden="true"');
        expect(populatedHtml).not.toContain('data-testid="issue-checklist-section" data-empty-hidden="true"');
    });

    it('renders Assign to me and inline issue type switcher only when eligible', () => {
        const prevProps = mockPageProps;
        mockPageProps = { auth: { user: detailFixture.issue.reporter }, canAccessAdmin: true };
        try {
            const taskType = detailFixture.issue.issue_type;
            const bugType = { ...taskType, id: 2, slug: 'bug', name: 'Bug' };
            const eligibleHtml = renderToStaticMarkup(
                <IssueDetailView
                    {...detailFixture}
                    metadata={{
                        ...detailFixture.metadata,
                        users: [detailFixture.issue.reporter],
                        issueTypes: [taskType, bugType],
                    }}
                    layout="modal"
                />,
            );
            expect(eligibleHtml).toContain('data-testid="assign-to-me-btn"');
            expect(eligibleHtml).toContain('data-testid="issue-type-switch-btn"');

            const assignedHtml = renderToStaticMarkup(
                <IssueDetailView
                    {...detailFixture}
                    issue={{ ...detailFixture.issue, assignee_id: detailFixture.issue.reporter.id }}
                    metadata={{
                        ...detailFixture.metadata,
                        users: [detailFixture.issue.reporter],
                        issueTypes: [taskType],
                    }}
                    layout="modal"
                />,
            );
            expect(assignedHtml).not.toContain('data-testid="assign-to-me-btn"');
            expect(assignedHtml).not.toContain('data-testid="issue-type-switch-btn"');
        } finally {
            mockPageProps = prevProps;
        }
    });

    it('renders child progress bar, assignee initials, inline status select, and Epic child add trigger', () => {
        const taskType = detailFixture.issue.issue_type;
        const epicType = { ...taskType, id: 9, slug: 'epic', name: 'Epic', hierarchy_level: 2 };
        const doneStatus = { ...detailFixture.issue.status, id: 2, name: 'Done', category: 'done' as const };
        const epicChild = {
            id: 201,
            key: 'ACME-201',
            summary: 'Epic child task',
            issue_type: taskType,
            status: doneStatus,
            priority: detailFixture.issue.priority,
            assignee: detailFixture.issue.reporter,
            story_points: 3,
            parent_id: detailFixture.issue.id,
            epic_id: detailFixture.issue.id,
            updated_at: '2026-12-17T00:00:00Z',
        };
        const html = renderToStaticMarkup(
            <IssueDetailView
                {...detailFixture}
                issue={{ ...detailFixture.issue, issue_type: epicType, issue_type_id: epicType.id }}
                epicChildren={[epicChild]}
                metadata={{
                    ...detailFixture.metadata,
                    issueTypes: [taskType, epicType],
                    statuses: [detailFixture.issue.status, doneStatus],
                }}
                layout="modal"
            />,
        );
        expect(html).toContain('data-testid="child-issues-progress"');
        expect(html).toContain('data-testid="child-issues-toggle-btn"');
        expect(html).toContain('data-testid="child-status-select-201"');
        expect(html).toContain('data-testid="add-subtask-toggle"');
        expect(html).toContain('data-testid="child-issues-more-btn"');
        expect(html).toContain('aria-label="issues.addChildIssue"');
        expect(html).not.toContain('<span>issues.addChildIssue</span>');
        expect(html).toContain('data-testid="advanced-scheduling-toggle-btn"');
        expect(html).toContain('data-testid="linked-docs-toggle-btn"');
        expect(html).toContain('data-testid="time-tracking-toggle-btn"');
        expect(html).toContain('AL');
    });

    it('renders icon-only On Hold toggle with aria-label and pressed state for active and paused issues', () => {
        const activeHtml = renderToStaticMarkup(
            <IssueDetailView {...detailFixture} issue={{ ...detailFixture.issue, is_on_hold: false }} layout="modal" />,
        );
        expect(activeHtml).toContain('data-testid="toggle-on-hold-btn"');
        expect(activeHtml).toContain('aria-label="powerUx.onHold"');
        expect(activeHtml).toContain('aria-pressed="false"');
        expect(activeHtml).not.toContain('<span>powerUx.onHold</span>');

        const pausedHtml = renderToStaticMarkup(
            <IssueDetailView
                {...detailFixture}
                issue={{ ...detailFixture.issue, is_on_hold: true, on_hold_reason: 'Waiting on vendor' }}
                layout="modal"
            />,
        );
        expect(pausedHtml).toContain('data-testid="toggle-on-hold-btn"');
        expect(pausedHtml).toContain('aria-label="powerUx.resume"');
        expect(pausedHtml).toContain('aria-pressed="true"');
        expect(pausedHtml).not.toContain('<span>powerUx.resume</span>');
    });

    it('applies status category tint classes to the status bar and button for to_do, in_progress, and done', () => {
        const todoHtml = renderToStaticMarkup(
            <IssueDetailView
                {...detailFixture}
                issue={{ ...detailFixture.issue, status: { ...detailFixture.issue.status, category: 'to_do' } }}
                layout="modal"
            />,
        );
        expect(todoHtml).toContain('data-status-category="to_do"');
        expect(todoHtml).toContain('bg-slate-100/85');

        const inProgressHtml = renderToStaticMarkup(
            <IssueDetailView
                {...detailFixture}
                issue={{ ...detailFixture.issue, status: { ...detailFixture.issue.status, category: 'in_progress' } }}
                layout="modal"
            />,
        );
        expect(inProgressHtml).toContain('data-status-category="in_progress"');
        expect(inProgressHtml).toContain('bg-blue-50/95');

        const doneHtml = renderToStaticMarkup(
            <IssueDetailView
                {...detailFixture}
                issue={{ ...detailFixture.issue, status: { ...detailFixture.issue.status, category: 'done' } }}
                layout="modal"
            />,
        );
        expect(doneHtml).toContain('data-status-category="done"');
        expect(doneHtml).toContain('bg-emerald-50/95');
    });

    it('prevents closing the issue modal on Escape while inline editing is active', () => {
        const inlineRoot = {
            querySelector: (selector: string) => (selector === '[data-inline-editing="true"]' ? ({} as Element) : null),
        } as unknown as ParentNode;
        const cleanRoot = {
            querySelector: () => null,
        } as unknown as ParentNode;

        expect(shouldPreventIssueDialogEscape({ defaultPrevented: true, target: null }, cleanRoot, null)).toBe(true);
        expect(shouldPreventIssueDialogEscape({ defaultPrevented: false, target: null }, inlineRoot, null)).toBe(true);
        expect(shouldPreventIssueDialogEscape({ defaultPrevented: false, target: null }, cleanRoot, null)).toBe(false);
    });
});

describe('issue preview address', () => {
    const issue = { id: 42, fullUrl: '/browse/ACME-42' };

    it('adds, switches and removes the open issue without touching the rest of the address', () => {
        const opened = urlWithSelectedIssue('/projects/3/issues?list=7&q=login#top', issue);
        expect(opened).toBe('/projects/3/issues?list=7&q=login&selectedIssue=ACME-42#top');
        expect(urlWithSelectedIssue(opened, { fullUrl: '/browse/ACME-43' })).toBe(
            '/projects/3/issues?list=7&q=login&selectedIssue=ACME-43#top',
        );
        expect(urlWithSelectedIssue(opened, null)).toBe('/projects/3/issues?list=7&q=login#top');
    });

    it('leaves an address that already matches unchanged', () => {
        const pinned = '/projects/3/board?qf=1,2&selectedIssue=ACME-42';
        expect(urlWithSelectedIssue(pinned, issue)).toBe(pinned);
        expect(urlWithSelectedIssue('/projects/3/board?qf=1,2', null)).toBe('/projects/3/board?qf=1,2');
    });

    it('opens only a valid issue key from the address', () => {
        expect(selectedIssueFromUrl('/projects/3/issues?selectedIssue=acme-42')).toEqual({
            fullUrl: '/browse/ACME-42',
        });
        expect(selectedIssueFromUrl('/projects/3/issues')).toBeNull();
        expect(selectedIssueFromUrl('/projects/3/issues?selectedIssue=../admin')).toBeNull();
    });
});
