import type { ReactNode } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vite-plus/test';
import { DocumentInfoTab } from '@/components/docs/DocumentInfoTab';
import { TipTapRenderer } from '@/components/editor/TipTapEditor';
import { TooltipProvider } from '@/components/ui/tooltip';
import type { PageDto } from '@/types/docs';

vi.mock('@inertiajs/react', () => ({
    Link: ({ href, children, className }: { href: string; children: ReactNode; className?: string }) => (
        <a href={href} className={className}>
            {children}
        </a>
    ),
}));

vi.mock('@/i18n', () => ({
    useTranslation: () => ({
        locale: 'en',
        t: (key: string, params?: Record<string, unknown>) => (params ? `${key}:${JSON.stringify(params)}` : key),
    }),
}));

describe('TipTapRenderer', () => {
    it('renders all technical, layout, macro nodes and rich inline marks safely', () => {
        const doc: Record<string, unknown> = {
            type: 'doc',
            content: [
                {
                    type: 'paragraph',
                    content: [
                        {
                            type: 'text',
                            text: 'Colored',
                            marks: [
                                { type: 'textStyle', attrs: { color: '#0C66E4' } },
                                { type: 'highlight', attrs: { color: '#FFF0B3' } },
                                { type: 'subscript' },
                            ],
                        },
                        {
                            type: 'text',
                            text: 'Super',
                            marks: [{ type: 'superscript' }],
                        },
                        {
                            type: 'text',
                            text: 'BadColor',
                            marks: [
                                { type: 'textStyle', attrs: { color: 'expression(alert(1))' } },
                                { type: 'highlight', attrs: { color: 'url(javascript:alert(1))' } },
                            ],
                        },
                        {
                            type: 'text',
                            text: 'BadLink',
                            marks: [{ type: 'link', attrs: { href: 'javascript:alert(1)' } }],
                        },
                        { type: 'statusBadge', attrs: { label: 'Ready', color: 'green' } },
                        { type: 'dateInline', attrs: { date: '2026-12-20' } },
                        { type: 'anchor', attrs: { id: 'arch-overview' } },
                        { type: 'mathInline', attrs: { latex: 'x^2 + y^2' } },
                        { type: 'footnoteReference', attrs: { id: 'fn1' } },
                    ],
                },
                {
                    type: 'mermaidBlock',
                    attrs: { code: 'graph TD; A-->B;', view_mode: 'preview' },
                },
                {
                    type: 'codeBlock',
                    attrs: {
                        language: 'rust',
                        filename: 'src/main.rs',
                        show_line_numbers: true,
                        word_wrap: true,
                    },
                    content: [{ type: 'text', text: 'fn main() {}' }],
                },
                {
                    type: 'codeBlock',
                    attrs: { language: 'mermaid' },
                    content: [{ type: 'text', text: 'sequenceDiagram\nA->>B: Hi' }],
                },
                {
                    type: 'mathBlock',
                    attrs: { latex: '\\sum_{i=1}^n i' },
                },
                {
                    type: 'layoutColumns',
                    attrs: { columns: 2 },
                    content: [
                        {
                            type: 'layoutColumn',
                            content: [{ type: 'paragraph', content: [{ type: 'text', text: 'Col 1' }] }],
                        },
                        {
                            type: 'layoutColumn',
                            content: [{ type: 'paragraph', content: [{ type: 'text', text: 'Col 2' }] }],
                        },
                    ],
                },
                {
                    type: 'tabsBlock',
                    attrs: { active_tab: 0 },
                    content: [
                        {
                            type: 'tabPanel',
                            attrs: { title: 'TypeScript', language: 'ts' },
                            content: [{ type: 'paragraph', content: [{ type: 'text', text: 'Tab body 1' }] }],
                        },
                        {
                            type: 'tabPanel',
                            attrs: { title: 'Rust', language: 'rs' },
                            content: [{ type: 'paragraph', content: [{ type: 'text', text: 'Tab body 2' }] }],
                        },
                    ],
                },
                {
                    type: 'excerpt',
                    attrs: { name: 'summary', hidden: false },
                    content: [{ type: 'paragraph', content: [{ type: 'text', text: 'Visible excerpt' }] }],
                },
                {
                    type: 'excerpt',
                    attrs: { name: 'secret-summary', hidden: true },
                    content: [{ type: 'paragraph', content: [{ type: 'text', text: 'Hidden excerpt text' }] }],
                },
                {
                    type: 'excerptInclude',
                    attrs: { page_id: 42, excerpt_name: 'summary', show_panel: true },
                },
                {
                    type: 'contentByLabel',
                    attrs: { labels: ['rfc'], scope: 'space', limit: 10, show_excerpt: false },
                },
                {
                    type: 'pagePropertiesReport',
                    attrs: { labels: ['spec'], columns: ['owner', 'summary'], limit: 10 },
                },
                {
                    type: 'inlineTasksReport',
                    attrs: { scope: 'space', status: 'pending', limit: 20 },
                },
                {
                    type: 'footnoteDefinition',
                    attrs: { id: 'fn1' },
                    content: [{ type: 'paragraph', content: [{ type: 'text', text: 'Footnote explanation' }] }],
                },
            ],
        };

        const html = renderToStaticMarkup(
            <TooltipProvider>
                <TipTapRenderer doc={doc} />
            </TooltipProvider>,
        );

        expect(html).toContain('color:#0C66E4');
        expect(html).toContain('background-color:#FFF0B3');
        expect(html).toContain('<sub>');
        expect(html).toContain('<sup>');
        expect(html).not.toContain('expression(alert');
        expect(html).not.toContain('javascript:alert');
        expect(html).toContain('data-testid="doc-status-badge"');
        expect(html).toContain('data-date-inline="2026-12-20"');
        expect(html).toContain('data-anchor-node="arch-overview"');
        expect(html).toContain('data-testid="doc-math-inline"');
        expect(html).toContain('data-testid="doc-footnote-ref"');
        expect(html).toContain('data-testid="doc-mermaid-block"');
        expect(html).toContain('data-filename="src/main.rs"');
        expect(html).toContain('data-line-numbers="true"');
        expect(html).toContain('data-word-wrap="true"');
        expect(html).toContain('data-testid="doc-math-block"');
        expect(html).toContain('data-testid="doc-layout-columns"');
        expect(html).toContain('Col 1');
        expect(html).toContain('Col 2');
        expect(html).toContain('data-testid="doc-tabs-block"');
        expect(html).toContain('Tab body 1');
        expect(html).toContain('Visible excerpt');
        expect(html).not.toContain('Hidden excerpt text');
        expect(html).toContain('data-testid="doc-excerpt-include"');
        expect(html).toContain('data-testid="doc-content-by-label"');
        expect(html).toContain('data-testid="doc-properties-report"');
        expect(html).toContain('data-testid="doc-inline-tasks-report"');
        expect(html).toContain('data-testid="doc-footnote-def"');
        expect(html).toContain('Footnote explanation');
    });

    it('renders DocumentInfoTab page properties form when editable and summary in readonly', () => {
        const page: PageDto = {
            id: 7,
            organization_id: 1,
            parent_id: null,
            title: 'Architecture Spec',
            slug: 'architecture-spec',
            icon_emoji: '📐',
            logo_props: null,
            cover_color: null,
            access: 'public',
            is_locked: false,
            is_global: false,
            scope: 'workspace',
            view_props: null,
            properties: {
                summary: 'Core architecture decisions',
                owner: 'Platform Team',
                custom: { status: 'Approved', tier: 'P0' },
            },
            content_json: null,
            content_version: 1,
            owned_by_id: 1,
            owner: null,
            project_id: null,
            project: null,
            archived_at: null,
            created_at: '2026-12-15T10:00:00Z',
            updated_at: '2026-12-15T12:00:00Z',
            is_favorite: false,
            labels: [],
            url: '/docs/7',
        };

        const editableHtml = renderToStaticMarkup(
            <DocumentInfoTab
                page={page}
                stats={{ words: 120, characters: 700, paragraphs: 4, reading_time_seconds: 36 }}
                contributors={[]}
                orgLabels={[]}
                canEdit={true}
                linkedIssues={[]}
                backlinks={[]}
                forwardLinks={[]}
                onAttachLabel={vi.fn()}
                onDetachLabel={vi.fn()}
                onUpdateProperties={vi.fn(async () => true)}
            />,
        );

        expect(editableHtml).toContain('data-testid="doc-properties-form"');
        expect(editableHtml).toContain('Core architecture decisions');
        expect(editableHtml).toContain('Platform Team');
        expect(editableHtml).toContain('Approved');

        const readonlyHtml = renderToStaticMarkup(
            <DocumentInfoTab
                page={page}
                stats={{ words: 120, characters: 700, paragraphs: 4, reading_time_seconds: 36 }}
                contributors={[]}
                orgLabels={[]}
                canEdit={false}
                linkedIssues={[]}
                backlinks={[]}
                forwardLinks={[]}
                onAttachLabel={vi.fn()}
                onDetachLabel={vi.fn()}
            />,
        );

        expect(readonlyHtml).toContain('data-testid="doc-properties-readonly"');
        expect(readonlyHtml).toContain('Core architecture decisions');
        expect(readonlyHtml).toContain('Platform Team');
    });
});
