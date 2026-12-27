import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vitest';
import { TooltipProvider } from '@/components/ui/tooltip';
import type { UserSummary } from '@/types/auth';
import type { ChecklistItemDto } from '@/types/issue';

vi.mock('@inertiajs/react', () => ({
    Link: ({ href, children, ...rest }: { href: string; children?: React.ReactNode }) => (
        <a href={href} {...rest}>
            {children}
        </a>
    ),
}));

vi.mock('@laravel/echo-react', () => ({
    useConnectionStatus: () => 'connected',
    useEchoPresence: () => ({ channel: () => null }),
}));

vi.mock('@/i18n', () => ({
    useTranslation: () => ({
        t: (key: string, params?: Record<string, string | number>) =>
            params ? `${key}:${JSON.stringify(params)}` : key,
        locale: 'vi',
    }),
}));

import { IssueChecklistPanel } from '../IssueChecklistPanel';
import { PresenceBar } from '../PresenceBar';

function makeUser(id: number, name: string, email: string): UserSummary {
    return {
        id,
        name,
        email,
        avatar_url: null,
        job_title: null,
        department: null,
        timezone: 'Asia/Ho_Chi_Minh',
        locale: 'vi',
        theme: 'light',
        email_verified_at: null,
        active_organization_id: 1,
        has_password: true,
        provider: null,
    };
}

const users: UserSummary[] = [
    makeUser(1, 'Sample Member (HN | ACME)', 'member@example.com'),
    makeUser(2, 'Ada Lovelace', 'ada@example.com'),
];

const items: ChecklistItemDto[] = [
    {
        id: 2,
        issue_id: 42,
        title: 'Cái gì cơ',
        is_completed: false,
        position: 0,
        assignee_id: 1,
        assignee: users[0],
        converted_issue_id: null,
        converted_issue: null,
        created_at: '2026-12-17T00:00:00Z',
        updated_at: '2026-12-17T00:00:00Z',
    },
    {
        id: 3,
        issue_id: 42,
        title: 'Mục chưa giao',
        is_completed: false,
        position: 1,
        assignee_id: null,
        assignee: null,
        converted_issue_id: null,
        converted_issue: null,
        created_at: '2026-12-17T00:00:00Z',
        updated_at: '2026-12-17T00:00:00Z',
    },
];

describe('PresenceBar', () => {
    it('renders icon-only realtime badge without visible status text', () => {
        const html = renderToStaticMarkup(
            <TooltipProvider>
                <PresenceBar issueId={42} />
            </TooltipProvider>,
        );

        expect(html).toContain('data-testid="realtime-status-badge"');
        expect(html).toContain('aria-label="issues.liveConnected"');
        expect(html).not.toContain('>issues.liveConnected<');
    });
});

describe('IssueChecklistPanel', () => {
    it('renders compact count pill next to title without progress bar or ring', () => {
        const html = renderToStaticMarkup(
            <TooltipProvider>
                <IssueChecklistPanel issueId={42} initialItems={items} users={users} canEdit />
            </TooltipProvider>,
        );

        expect(html).toContain('data-testid="checklist-progress-label"');
        expect(html).toContain('0/2');
        expect(html).not.toContain('role="progressbar"');
        expect(html).not.toContain('data-testid="checklist-progress-bar"');
        expect(html).not.toContain('>checklists.progress:');
    });

    it('renders compact single-row checklist items with avatar/person assignee picker instead of name badge and select row', () => {
        const html = renderToStaticMarkup(
            <TooltipProvider>
                <IssueChecklistPanel issueId={42} initialItems={items} users={users} canEdit />
            </TooltipProvider>,
        );

        expect(html).toContain('data-testid="checklist-assignee-btn-2"');
        expect(html).toContain('aria-label="Sample Member (HN | ACME)"');
        expect(html).toContain('data-testid="checklist-assignee-btn-3"');
        expect(html).toContain('aria-label="checklists.unassigned"');
        expect(html).not.toContain('>Sample Member (HN | ACME)<');
    });

    it('hides the add form by default behind an icon-only + toggle and renders collapse chevron', () => {
        const closedHtml = renderToStaticMarkup(
            <TooltipProvider>
                <IssueChecklistPanel issueId={42} initialItems={items} users={users} canEdit />
            </TooltipProvider>,
        );
        expect(closedHtml).toContain('data-testid="checklist-toggle-btn"');
        expect(closedHtml).toContain('aria-expanded="true"');
        expect(closedHtml).toContain('data-testid="add-checklist-toggle"');
        expect(closedHtml).toContain('aria-label="issues.addChecklistItem"');
        expect(closedHtml).not.toContain('data-testid="checklist-add-input"');

        const openHtml = renderToStaticMarkup(
            <TooltipProvider>
                <IssueChecklistPanel issueId={42} initialItems={items} users={users} canEdit defaultAddingNonce={1} />
            </TooltipProvider>,
        );
        expect(openHtml).toContain('data-testid="checklist-add-input"');
    });

    it('caps visible items at 5 by default and renders Show more toggle when > 5 items exist', () => {
        const makeItem = (id: number): ChecklistItemDto => ({
            ...items[1],
            id,
            title: `Checklist item ${id}`,
            position: id,
        });
        const fiveHtml = renderToStaticMarkup(
            <TooltipProvider>
                <IssueChecklistPanel issueId={42} initialItems={[1, 2, 3, 4, 5].map(makeItem)} users={users} canEdit />
            </TooltipProvider>,
        );
        expect(fiveHtml).toContain('data-testid="checklist-item-5"');
        expect(fiveHtml).not.toContain('data-testid="checklist-show-all-btn"');

        const sevenHtml = renderToStaticMarkup(
            <TooltipProvider>
                <IssueChecklistPanel
                    issueId={42}
                    initialItems={[1, 2, 3, 4, 5, 6, 7].map(makeItem)}
                    users={users}
                    canEdit
                />
            </TooltipProvider>,
        );
        expect(sevenHtml).toContain('data-testid="checklist-item-5"');
        expect(sevenHtml).not.toContain('data-testid="checklist-item-6"');
        expect(sevenHtml).toContain('data-testid="checklist-show-all-btn"');
        expect(sevenHtml).toContain('checklists.showMore');
        expect(sevenHtml).toContain('5 / 7');
    });
});
