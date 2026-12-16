import type { ReactNode } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import { PublicDocRenderer } from '@/components/docs/PublicDocRenderer';
import { PagePreviewCardContent } from '@/components/docs/PageLinkPreviewPopover';
import {
    JqlIssuesBlockCard,
    sanitizeJqlColumns,
    sanitizeJqlLimit,
    sanitizeJqlViewMode,
} from '@/components/editor/extensions/JqlIssuesBlockNode';
import { TipTapRenderer } from '@/components/editor/TipTapEditor';
import { TooltipProvider } from '@/components/ui/tooltip';
import {
    clearPagePreviewCache,
    fetchPagePreview,
    getCachedPagePreview,
    parseInternalDocPageId,
} from '@/lib/docsPreviewCache';

vi.mock('@inertiajs/react', () => ({
    Link: ({ href, children, className }: { href: string; children: ReactNode; className?: string }) => (
        <a href={href} className={className}>
            {children}
        </a>
    ),
}));

vi.mock('@laravel/echo-react', () => ({
    echoIsConfigured: () => false,
    useEcho: vi.fn(),
    useEchoPresence: () => ({ channel: () => null }),
}));

vi.mock('@/i18n', () => ({
    useTranslation: () => ({
        locale: 'en',
        t: (key: string, params?: Record<string, unknown>) => (params ? `${key}:${JSON.stringify(params)}` : key),
    }),
}));

describe('JqlIssuesBlock and PageLinkPreview', () => {
    beforeEach(() => {
        clearPagePreviewCache();
        vi.restoreAllMocks();
    });

    it('sanitizes JQL macro attributes and renders Table/Board cards plus TipTap & Public redaction', () => {
        expect(sanitizeJqlViewMode('board')).toBe('board');
        expect(sanitizeJqlViewMode('unknown')).toBe('table');
        expect(sanitizeJqlLimit(0)).toBe(1);
        expect(sanitizeJqlLimit(999)).toBe(50);
        expect(sanitizeJqlColumns(['key', 'invalid', 'due_date', 'key'])).toEqual(['key', 'due_date']);

        const tableHtml = renderToStaticMarkup(
            <TooltipProvider>
                <JqlIssuesBlockCard
                    jql="project = ENG ORDER BY updated DESC"
                    viewMode="table"
                    columns={['key', 'summary', 'status', 'story_points', 'due_date']}
                />
            </TooltipProvider>,
        );
        expect(tableHtml).toContain('project = ENG ORDER BY updated DESC');

        const boardHtml = renderToStaticMarkup(
            <TooltipProvider>
                <JqlIssuesBlockCard jql="" savedFilterId={12} savedFilterName="Critical Bugs" viewMode="board" />
            </TooltipProvider>,
        );
        expect(boardHtml).toContain('Critical Bugs');

        const doc = {
            type: 'doc',
            content: [
                {
                    type: 'jqlIssuesBlock',
                    attrs: {
                        jql: 'project = ENG',
                        saved_filter_name: 'Eng Sprint Filter',
                        view_mode: 'table',
                        columns: ['key', 'summary'],
                    },
                },
            ],
        };
        const renderedHtml = renderToStaticMarkup(
            <TooltipProvider>
                <TipTapRenderer doc={doc} />
            </TooltipProvider>,
        );
        expect(renderedHtml).toContain('data-testid="doc-jql-issues-block"');
        expect(renderedHtml).toContain('Eng Sprint Filter');

        const publicHtml = renderToStaticMarkup(<PublicDocRenderer doc={doc} />);
        expect(publicHtml).toContain('docs.publicReader.restrictedPage');
        expect(publicHtml).not.toContain('Eng Sprint Filter');
    });

    it('renders Hover Link Preview states safely without leaking restricted pages or owner emails', () => {
        const loadingHtml = renderToStaticMarkup(<PagePreviewCardContent loading={true} result={null} />);
        expect(loadingHtml).toContain('data-testid="page-link-preview-loading"');

        const restrictedHtml = renderToStaticMarkup(
            <PagePreviewCardContent loading={false} result={{ status: 'restricted' }} />,
        );
        expect(restrictedHtml).toContain('data-testid="page-link-preview-restricted"');
        expect(restrictedHtml).toContain('data-restricted="true"');

        const okHtml = renderToStaticMarkup(
            <PagePreviewCardContent
                loading={false}
                result={{
                    status: 'ok',
                    data: {
                        id: 42,
                        title: 'Zero-Downtime Migrations',
                        icon_emoji: '🛡️',
                        url: '/docs/42',
                        space: { id: 2, key: 'ENG', name: 'Engineering', icon_emoji: '⚙️' },
                        owner: { id: 9, name: 'Alice Principal', avatar_url: null },
                        verification_status: 'verified',
                        verified_until: '2027-01-01T00:00:00Z',
                        approval_status: 'approved',
                        excerpt: 'Always run expand-and-contract migrations in two releases.',
                        updated_at: '2026-12-16T00:00:00Z',
                    },
                }}
            />,
        );
        expect(okHtml).toContain('data-testid="page-link-preview-42"');
        expect(okHtml).toContain('Zero-Downtime Migrations');
        expect(okHtml).toContain('Engineering');
        expect(okHtml).toContain('data-testid="page-preview-verified-badge"');
        expect(okHtml).toContain('Alice Principal');
        expect(okHtml).toContain('expand-and-contract');
    });

    it('parses internal doc links and caches/deduplicates preview fetches including 404 restricted responses', async () => {
        expect(parseInternalDocPageId('/docs/42')).toBe(42);
        expect(parseInternalDocPageId('/projects/5/docs/108?view=preview#heading')).toBe(108);
        expect(parseInternalDocPageId('https://evil.example/docs/42')).toBeNull();
        expect(parseInternalDocPageId('//evil.example/docs/42')).toBeNull();

        const fetchMock = vi
            .fn()
            .mockResolvedValue(new Response(JSON.stringify({ message: 'Not Found' }), { status: 404 }));
        vi.stubGlobal('fetch', fetchMock);

        const [r1, r2] = await Promise.all([fetchPagePreview(77), fetchPagePreview(77)]);
        expect(r1).toEqual({ status: 'restricted' });
        expect(r2).toEqual({ status: 'restricted' });
        expect(fetchMock).toHaveBeenCalledTimes(1);
        expect(getCachedPagePreview(77)).toEqual({ status: 'restricted' });
    });
});
