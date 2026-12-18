import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vite-plus/test';
import type { UserSummary } from '@/types/auth';
import type { ActivityDto, CommentDto, WorklogDto } from '@/types/issue';
import { ActivityStream } from '../ActivityStream';

vi.mock('@inertiajs/react', () => ({
    Link: ({ href, children, ...props }: { href: string; children?: React.ReactNode }) => (
        <a href={href} {...props}>
            {children}
        </a>
    ),
    router: { delete: vi.fn(), post: vi.fn(), patch: vi.fn() },
}));

vi.mock('@/i18n', () => ({
    useTranslation: () => ({ locale: 'en', t: (key: string) => key }),
}));

vi.mock('@/components/editor/TipTapEditor', () => ({
    TipTapEditor: () => <div data-testid="mock-editor" />,
    TipTapRenderer: ({ fallbackText }: { fallbackText?: string | null }) => <span>{fallbackText}</span>,
}));

const alice: UserSummary = {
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

const comments: CommentDto[] = [
    {
        id: 10,
        issue_id: 1,
        author: alice,
        body_json: { type: 'doc', content: [] },
        body_text: 'Middle comment',
        edited_at: null,
        created_at: '2026-12-17T10:00:00Z',
        updated_at: '2026-12-17T10:00:00Z',
        reactions: [],
        can_edit: false,
        can_delete: false,
    },
];

const activities: ActivityDto[] = [
    {
        id: 20,
        actor: alice,
        action: 'updated',
        field_name: 'flagged',
        old_display: 'No',
        new_display: 'Yes',
        created_at: '2026-12-17T12:00:00Z',
    },
    {
        id: 21,
        actor: alice,
        action: 'commented',
        field_name: 'comment',
        old_display: null,
        new_display: null,
        created_at: '2026-12-17T10:00:00Z',
    },
    {
        id: 22,
        actor: alice,
        action: 'worklog',
        field_name: 'time_spent_minutes',
        old_display: null,
        new_display: '1h',
        created_at: '2026-12-17T08:00:00Z',
    },
];

const worklogs: WorklogDto[] = [
    {
        id: 30,
        author: alice,
        time_spent_minutes: 60,
        started_at: '2026-12-17T08:00:00Z',
        description: 'Early log',
        created_at: '2026-12-17T08:00:00Z',
        can_delete: false,
    },
];

describe('ActivityStream', () => {
    it('merges comments, activities, and worklogs newest-first in All tab without duplicate comment/worklog rows', () => {
        const html = renderToStaticMarkup(
            <ActivityStream
                issueId={1}
                comments={comments}
                activities={activities}
                worklogs={worklogs}
                canComment={false}
                defaultTab="all"
            />,
        );

        expect(html).toContain('data-testid="activity-sort-btn"');
        expect(html).toContain('issues.newestFirst');
        expect(html).toContain('data-testid="activity-merged-timeline"');
        expect(html).toContain('issues.activityActions.updated issues.activityFields.flagged');
        expect(html).not.toContain('data-testid="activity-item-21"');
        expect(html).not.toContain('data-testid="activity-item-22"');

        const activityPos = html.indexOf('data-testid="activity-item-20"');
        const commentPos = html.indexOf('data-testid="comment-10"');
        const worklogPos = html.indexOf('data-testid="worklog-item-30"');
        expect(activityPos).toBeGreaterThan(-1);
        expect(activityPos).toBeLessThan(commentPos);
        expect(commentPos).toBeLessThan(worklogPos);
    });

    it('renders compact single-row Activity header with active tab subtitle and icon-only tab controls', () => {
        const html = renderToStaticMarkup(
            <ActivityStream
                issueId={1}
                comments={comments}
                activities={activities}
                worklogs={worklogs}
                canComment={false}
                defaultTab="comments"
            />,
        );

        expect(html).toContain('data-testid="activity-toggle-btn"');
        expect(html).toContain('data-testid="activity-active-tab-label"');
        expect(html).toContain('issues.tabComments (1)');
        expect(html).toContain('data-testid="activity-tab-all"');
        expect(html).toContain('data-testid="activity-tab-comments"');
        expect(html).toContain('data-testid="activity-tab-history"');
        expect(html).toContain('data-testid="activity-tab-worklog"');
        expect(html).not.toContain('<span>issues.newestFirst</span>');
    });

    it('renders inline readable history entries, filters creation baseline rows, and renders clickable issue chips', () => {
        const historyActivities: ActivityDto[] = [
            {
                id: 100,
                actor: alice,
                action: 'created',
                field_name: null,
                old_display: null,
                new_display: 'ACME-1 created',
                created_at: '2026-12-17T08:00:00Z',
            },
            {
                id: 101,
                actor: alice,
                action: 'created',
                field_name: 'status_id',
                old_display: null,
                new_display: 'To Do',
                created_at: '2026-12-17T08:00:00Z',
            },
            {
                id: 102,
                actor: alice,
                action: 'updated',
                field_name: 'status_id',
                old_display: 'To Do',
                new_display: 'In Progress',
                created_at: '2026-12-17T09:00:00Z',
            },
            {
                id: 103,
                actor: alice,
                action: 'linked',
                field_name: 'link',
                old_display: null,
                new_display: 'blocks ACME-33',
                created_at: '2026-12-17T10:00:00Z',
            },
        ];

        const html = renderToStaticMarkup(
            <ActivityStream
                issueId={1}
                comments={[]}
                activities={historyActivities}
                canComment={false}
                defaultTab="history"
            />,
        );

        expect(html).toContain('data-testid="activity-item-100"');
        expect(html).toContain('issues.historyCreatedWorkItem');
        expect(html).not.toContain('data-testid="activity-item-101"');
        expect(html).toContain('data-testid="activity-item-102"');
        expect(html).toContain('issues.historyFrom');
        expect(html).toContain('issues.historyTo');
        expect(html).toContain('data-testid="history-issue-chip-ACME-33"');
        expect(html).toContain('issues.linkTypes.blocks');
    });

    it('renders Log time button inside the Worklog tab when onOpenWorklog is provided', () => {
        const emptyHtml = renderToStaticMarkup(
            <ActivityStream
                issueId={1}
                comments={[]}
                activities={[]}
                worklogs={[]}
                canComment={false}
                defaultTab="worklog"
                onOpenWorklog={vi.fn()}
            />,
        );
        expect(emptyHtml).toContain('data-testid="activity-log-work-btn"');
        expect(emptyHtml).toContain('issues.logWorkTitle');

        const populatedHtml = renderToStaticMarkup(
            <ActivityStream
                issueId={1}
                comments={[]}
                activities={[]}
                worklogs={worklogs}
                canComment={false}
                defaultTab="worklog"
                onOpenWorklog={vi.fn()}
            />,
        );
        expect(populatedHtml).toContain('data-testid="activity-log-work-btn"');
        expect(populatedHtml).toContain('data-testid="worklog-item-30"');
    });
});
