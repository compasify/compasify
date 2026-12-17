import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vite-plus/test';
import type { UserSummary } from '@/types/auth';
import type { ActivityDto, CommentDto, WorklogDto } from '@/types/issue';
import { ActivityStream } from '../ActivityStream';

vi.mock('@inertiajs/react', () => ({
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
});
