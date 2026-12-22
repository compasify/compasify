import type { ReactNode } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vite-plus/test';
import { buildConfluenceDraftTree, collectExpandableNodeIds, filterConfluenceDraftTree } from '@/lib/confluenceTree';
import type { ImportedDocDraftDto } from '@/types/enterprise-integrations';
import ProjectConfluence from '../Confluence';

vi.mock('@inertiajs/react', () => ({
    Head: () => null,
    Link: ({ href, children, className }: { href: string; children: ReactNode; className?: string }) => (
        <a href={href} className={className}>
            {children}
        </a>
    ),
    router: { post: vi.fn(), delete: vi.fn(), reload: vi.fn(), visit: vi.fn() },
}));
vi.mock('@/layouts/ProjectLayout', () => ({
    ProjectLayout: ({ children }: { children: ReactNode }) => <main>{children}</main>,
}));
vi.mock('@/i18n', () => ({ useTranslation: () => ({ locale: 'en', t: (key: string) => key }) }));
vi.mock('@/components/docs/PageImportModal', () => ({ PageImportModal: () => null }));
vi.mock('@/components/editor/TipTapEditor', () => ({ TipTapRenderer: () => null }));

const baseProject = {
    id: 3,
    organization_id: 1,
    key: 'ACME',
    name: 'ACME',
    description: null,
    template: 'kanban' as const,
    lead_id: null,
    default_assignee: 'unassigned' as const,
    avatar_color: '#0C66E4',
    permission_scheme_id: 1,
    category_id: null,
    notification_scheme_id: null,
    issue_counter: 10,
    archived_at: null,
};

function makeDraft(overrides: Partial<ImportedDocDraftDto>): ImportedDocDraftDto {
    return {
        id: 1,
        organization_id: 1,
        project_id: 3,
        batch_id: 10,
        external_page_id: '100',
        parent_external_id: null,
        title: 'Root',
        source_url: 'https://wiki.example.com/pages/100',
        content_json: { type: 'doc', content: [] },
        content_html: '',
        content_markdown: '',
        content_stripped: '',
        created_by: 1,
        created_at: '2026-12-18T00:00:00Z',
        updated_at: '2026-12-18T00:00:00Z',
        ...overrides,
    };
}

describe('confluenceTree helpers', () => {
    it('builds a naturally ordered parent-child tree and handles cycles safely', () => {
        const drafts = [
            makeDraft({ id: 1, external_page_id: 'p10', parent_external_id: 'root', title: '10. Runbook' }),
            makeDraft({ id: 2, external_page_id: 'p2', parent_external_id: 'root', title: '2. Architecture' }),
            makeDraft({ id: 3, external_page_id: 'root', parent_external_id: null, title: 'Engineering Home' }),
            makeDraft({ id: 4, external_page_id: 'p2a', parent_external_id: 'p2', title: 'Database Schema' }),
            makeDraft({ id: 5, external_page_id: 'cyc1', parent_external_id: 'cyc2', title: 'Cycle A' }),
            makeDraft({ id: 6, external_page_id: 'cyc2', parent_external_id: 'cyc1', title: 'Cycle B' }),
        ];

        const tree = buildConfluenceDraftTree(drafts);
        expect(tree.map((n) => n.draft.title)).toEqual(['Engineering Home', 'Cycle A']);
        expect(tree[0].children.map((n) => n.draft.title)).toEqual(['2. Architecture', '10. Runbook']);
        expect(tree[0].children[0].children.map((n) => n.draft.title)).toEqual(['Database Schema']);
        expect(tree[0].children[0].children[0].depth).toBe(2);
        expect(collectExpandableNodeIds(tree)).toEqual(['root', 'p2', 'cyc1']);

        const filtered = filterConfluenceDraftTree(tree, 'database');
        expect(filtered.map((n) => n.draft.title)).toEqual(['Engineering Home']);
        expect(filtered[0].children.map((n) => n.draft.title)).toEqual(['2. Architecture']);
        expect(filtered[0].children[0].children.map((n) => n.draft.title)).toEqual(['Database Schema']);
    });
});

describe('ProjectConfluence', () => {
    it('renders 3 segmented tabs and hierarchical page tree with promoted status', () => {
        const html = renderToStaticMarkup(
            <ProjectConfluence
                project={baseProject}
                canAdminister={true}
                importBatches={[
                    {
                        id: 10,
                        organization_id: 1,
                        project_id: 3,
                        confluence_instance_id: 1,
                        space_key: 'ENG',
                        started_by: 1,
                        status: 'completed',
                        pages_imported: 2,
                        error_message: null,
                        created_at: '2026-12-18T00:00:00Z',
                        updated_at: '2026-12-18T00:00:00Z',
                    },
                ]}
                drafts={[
                    makeDraft({
                        id: 1,
                        external_page_id: '100',
                        parent_external_id: null,
                        title: '1. Overview',
                        promoted_page_id: 55,
                        promoted_page_url: '/projects/3/docs/55',
                    }),
                    makeDraft({
                        id: 2,
                        external_page_id: '101',
                        parent_external_id: '100',
                        title: '1.1 API Guide',
                    }),
                ]}
            />,
        );

        expect(html).toContain('data-testid="confluence-tab-drafts"');
        expect(html).toContain('data-testid="confluence-tab-linked"');
        expect(html).toContain('data-testid="confluence-tab-explore"');
        expect(html).toContain('data-testid="confluence-draft-tree"');
        expect(html).toContain('1. Overview');
        expect(html).toContain('1.1 API Guide');
        expect(html).toContain('href="/projects/3/docs/55"');
        expect(html).toContain('padding-left:32px');
    });
});
