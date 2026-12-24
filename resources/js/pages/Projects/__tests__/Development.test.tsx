import type { ReactNode } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vite-plus/test';
import ProjectDevelopment from '../Development';

vi.mock('@inertiajs/react', () => ({
    Head: () => null,
    Link: ({ href, children, className }: { href: string; children: ReactNode; className?: string }) => (
        <a href={href} className={className}>
            {children}
        </a>
    ),
    router: { get: vi.fn() },
}));
vi.mock('@/layouts/ProjectLayout', () => ({
    ProjectLayout: ({ children }: { children: ReactNode }) => <main>{children}</main>,
}));
vi.mock('@/i18n', () => ({ useTranslation: () => ({ locale: 'en', t: (key: string) => key }) }));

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

describe('ProjectDevelopment', () => {
    const unlinked = {
        id: 8,
        project_id: 3,
        iid: 42,
        title: 'Unplanned change',
        draft: false,
        repo_name: 'acme/app',
        source_branch: 'patch-1',
        target_branch: 'main',
        url: 'https://gitlab.example.com/acme/app/-/merge_requests/42',
        author_username: 'dev',
        last_activity_at: '2026-12-24T08:00:00Z',
    };

    it('lists merge requests without a work item only while nothing is filtered', () => {
        const all = renderToStaticMarkup(
            <ProjectDevelopment project={baseProject} unlinkedMergeRequests={[unlinked]} />,
        );
        expect(all).toContain('Unplanned change');
        expect(all).toContain('projects.developmentPage.unlinked.link');

        const scoped = renderToStaticMarkup(
            <ProjectDevelopment project={baseProject} unlinkedMergeRequests={[unlinked]} issueKey="ACME-1" />,
        );
        expect(scoped).not.toContain('Unplanned change');
    });

    it('hides the filter toolbar and offers an integrations CTA when empty', () => {
        const html = renderToStaticMarkup(
            <ProjectDevelopment
                project={baseProject}
                devLinks={[]}
                counts={{ branches: 0, commits: 0, pull_requests: 0, ci_runs: 0 }}
                repoMappings={[]}
            />,
        );

        expect(html).not.toContain('data-testid="development-toolbar"');
        expect(html).toContain('projects.developmentPage.emptyTitle');
        expect(html).toContain('href="/projects/3/settings?section=integrations"');
    });

    it('renders the segmented filter tabs and structured table when dev links exist', () => {
        const html = renderToStaticMarkup(
            <ProjectDevelopment
                project={baseProject}
                devLinks={[
                    {
                        id: 11,
                        issue_id: 101,
                        issue_key: 'ACME-1',
                        issue_summary: 'Add GitHub webhook support',
                        dev_integration_id: 5,
                        kind: 'pull_request',
                        external_id: 'pr:acme/app#42',
                        title: '#42 Add webhook handler',
                        url: 'https://github.com/acme/app/pull/42',
                        repo_name: 'acme/app',
                        branch_name: 'feat/ACME-1-webhook',
                        status: 'merged',
                        author_name: 'octocat',
                        metadata: {},
                        occurred_at: '2026-12-18T10:00:00Z',
                    },
                ]}
                counts={{ branches: 1, commits: 2, pull_requests: 1, ci_runs: 0 }}
                kindFilter="pull_request"
            />,
        );

        expect(html).toContain('data-testid="development-toolbar"');
        expect(html).toContain('data-testid="development-filter-pull_request"');
        expect(html).toContain('aria-selected="true"');
        expect(html).toContain('bg-[var(--accent-subtle)] text-[var(--accent-fg)]');
        expect(html).toContain('<table');
        expect(html).toContain('ACME-1');
        expect(html).toContain('Add GitHub webhook support');
        expect(html).toContain('data-testid="development-clear-filters"');
    });

    it('shows filter empty state when active filters return no matches', () => {
        const html = renderToStaticMarkup(
            <ProjectDevelopment
                project={baseProject}
                devLinks={[]}
                counts={{ branches: 2, commits: 0, pull_requests: 0, ci_runs: 0 }}
                kindFilter="ci_run"
                searchQuery="deploy"
            />,
        );

        expect(html).toContain('data-testid="development-toolbar"');
        expect(html).toContain('data-testid="empty-state-filters"');
        expect(html).toContain('projects.developmentPage.noMatchesDesc');
    });
});
