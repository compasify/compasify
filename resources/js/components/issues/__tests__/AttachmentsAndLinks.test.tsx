import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vitest';
import { AttachmentLightbox } from '../AttachmentLightbox';
import { IssueLinksPanel } from '../IssueLinksPanel';
import type { IssueLinkDto, IssueTypeDto } from '@/types/issue';

vi.mock('@inertiajs/react', () => ({
    Link: ({ href, children, ...props }: { href: string; children: React.ReactNode }) => (
        <a href={href} {...props}>
            {children}
        </a>
    ),
    router: {
        post: vi.fn(),
        patch: vi.fn(),
        delete: vi.fn(),
    },
}));

vi.mock('@/i18n', () => ({
    useTranslation: () => ({
        t: (key: string) => key,
    }),
}));

vi.mock('@/components/ui/popover', async () => {
    const React = await import('react');
    const PopoverCtx = React.createContext(false);
    return {
        Popover: ({ open = false, children }: { open?: boolean; children: React.ReactNode }) => (
            <PopoverCtx.Provider value={open}>{children}</PopoverCtx.Provider>
        ),
        PopoverTrigger: ({ children }: { children: React.ReactNode }) => <>{children}</>,
        PopoverContent: ({ children, ...props }: React.HTMLAttributes<HTMLDivElement>) => {
            const open = React.useContext(PopoverCtx);
            return open ? (
                <div data-popover="true" {...props}>
                    {children}
                </div>
            ) : null;
        },
    };
});

const sampleTypes: IssueTypeDto[] = [
    {
        id: 1,
        organization_id: 1,
        name: 'Task',
        slug: 'task',
        description: null,
        icon: 'check-square',
        color: '#0C66E4',
        hierarchy_level: 1,
        is_subtask: false,
        is_system: true,
    },
    {
        id: 2,
        organization_id: 1,
        name: 'Story',
        slug: 'story',
        description: null,
        icon: 'bookmark',
        color: '#1F845A',
        hierarchy_level: 1,
        is_subtask: false,
        is_system: true,
    },
];

const sampleLink: IssueLinkDto = {
    id: 10,
    direction: 'inward',
    link_type: 'implements',
    label: 'is implemented by',
    related_issue: {
        id: 99,
        key: 'ACME-99',
        summary: 'Backend endpoint',
        issue_type: sampleTypes[0],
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
            name: 'Medium',
            slug: 'medium',
            rank: 3,
            color: '#E56910',
            icon: 'minus',
            is_default: true,
        },
        assignee: null,
        story_points: null,
        parent_id: null,
        epic_id: null,
        updated_at: '2026-12-18T00:00:00Z',
    },
};

describe('AttachmentLightbox', () => {
    it('renders Upload files and Add link tabs when opened', () => {
        const uploadHtml = renderToStaticMarkup(
            <AttachmentLightbox issueId={1} attachments={[]} canEdit canLink defaultAdding="file" />,
        );
        expect(uploadHtml).toContain('data-testid="attachments-toggle-btn"');
        expect(uploadHtml).toContain('data-testid="add-attachment-toggle"');
        expect(uploadHtml).toContain('aria-label="issues.addAttachment"');
        expect(uploadHtml).not.toContain('<span>issues.addAttachment</span>');
        expect(uploadHtml).toContain('data-popover="true"');
        expect(uploadHtml).toContain('data-testid="attachment-add-panel"');
        expect(uploadHtml).toContain('data-testid="attachment-tab-upload"');
        expect(uploadHtml).toContain('data-testid="attachment-tab-link"');
        expect(uploadHtml).toContain('data-testid="attachment-dropzone"');
        expect(uploadHtml).toContain('issues.attachmentDragHint');

        const linkHtml = renderToStaticMarkup(
            <AttachmentLightbox issueId={1} attachments={[]} canEdit canLink defaultAdding="link" />,
        );
        expect(linkHtml).toContain('data-testid="attachment-add-link-form"');
        expect(linkHtml).toContain('data-testid="attachment-web-link-url-input"');
        expect(linkHtml).toContain('data-testid="attachment-web-link-title-input"');
    });
});

describe('IssueLinksPanel', () => {
    it('renders Create new and Add existing tabs, relationship selector, and collapsed scheduling toggle', () => {
        const html = renderToStaticMarkup(
            <IssueLinksPanel
                issueId={1}
                projectId={3}
                issueTypes={sampleTypes}
                canCreateIssue
                links={[sampleLink]}
                canLink
                defaultAdding="issue"
            />,
        );
        expect(html).toContain('data-testid="links-toggle-btn"');
        expect(html).toContain('data-testid="add-link-toggle"');
        expect(html).toContain('aria-label="issues.addLink"');
        expect(html).not.toContain('<span>issues.addLink</span>');
        expect(html).toContain('data-popover="true"');
        expect(html).toContain('data-testid="link-issue-panel"');
        expect(html).toContain('data-testid="link-tab-create-new"');
        expect(html).toContain('data-testid="link-tab-add-existing"');
        expect(html).toContain('data-testid="link-relationship-select"');
        expect(html).toContain('data-testid="link-target-key-input"');
        expect(html).toContain('data-testid="link-scheduling-toggle"');
        expect(html).not.toContain('data-testid="link-scheduling-fields"');
        expect(html).toContain('issues.linkTypes.is_implemented_by');
        expect(html).toContain('ACME-99');
    });
});
