import type { ReactNode } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { expect, it, vi } from 'vite-plus/test';
import ProjectMemory from '../Memory';

vi.mock('@inertiajs/react', () => ({
    Form: ({ children }: { children: ReactNode }) => <form>{children}</form>,
    Head: () => null,
    Link: ({ href, children }: { href: string; children: ReactNode }) => <a href={href}>{children}</a>,
    router: {},
}));
vi.mock('@/layouts/ProjectLayout', () => ({
    ProjectLayout: ({ children }: { children: ReactNode }) => <main>{children}</main>,
}));
vi.mock('@/i18n', () => ({ useTranslation: () => ({ locale: 'en', t: (key: string) => key }) }));

it('renders legacy prototype names as source text and links verified sources', () => {
    const sources = ['constructor', 'toString', '__proto__', 'issue:10'];
    const html = renderToStaticMarkup(
        <ProjectMemory
            project={{
                id: 1,
                organization_id: 1,
                key: 'MEM',
                name: 'Memory',
                description: null,
                template: 'scrum',
                lead_id: null,
                default_assignee: 'unassigned',
                avatar_color: '#000',
                permission_scheme_id: 1,
                category_id: null,
                notification_scheme_id: null,
                issue_counter: 1,
                archived_at: null,
            }}
            memories={sources.map((source_ref, id) => ({
                id,
                source_ref,
                content: 'Memory entry',
                category: 'architecture',
                confidence: 100,
                version: 1,
                state: 'approved',
                pinned: false,
                expires_at: null,
            }))}
            sourceLinks={{ 'issue:10': '/projects/1/memory/issues/10' }}
            canApprove={false}
            canEdit={false}
            canDelete={false}
            canPropose={false}
            canCreate={false}
            aiEnabled={false}
            sprints={[]}
            search=""
            page={1}
            lastPage={1}
            total={sources.length}
        />,
    );

    for (const label of ['constructor', 'toString', '__proto__']) {
        expect(html).toContain(`>${label}</p>`);
    }
    expect(html).toContain('href="/projects/1/memory/issues/10">issue:10</a>');
});
