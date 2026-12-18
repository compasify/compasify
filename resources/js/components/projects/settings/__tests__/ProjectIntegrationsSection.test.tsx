import type { ReactNode } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vite-plus/test';
import {
    matchGitLabInstanceIdByUrl,
    normalizeGitLabRepoPath,
    ProjectIntegrationsSection,
} from '../ProjectIntegrationsSection';

vi.mock('@inertiajs/react', () => ({
    Link: ({ href, children, className }: { href: string; children: ReactNode; className?: string }) => (
        <a href={href} className={className}>
            {children}
        </a>
    ),
    router: { post: vi.fn(), patch: vi.fn(), delete: vi.fn() },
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

describe('ProjectIntegrationsSection', () => {
    it('shows direct setup links to Org Integrations when no org instances or webhooks exist', () => {
        const html = renderToStaticMarkup(
            <ProjectIntegrationsSection
                project={baseProject}
                canAdminister={true}
                confluenceInstances={[]}
                confluenceSpaceMappings={[]}
                gitlabInstances={[]}
                gitlabRepoMappings={[]}
                chatConnections={[]}
                chatProjectChannels={[]}
                ciAlertReceivers={[]}
                devIntegrations={[]}
            />,
        );

        expect(html).toContain('data-testid="project-git-webhooks-card"');
        expect(html).toContain('href="/admin/integrations?tab=git"');
        expect(html).toContain('href="/admin/integrations?tab=gitlab"');
        expect(html).toContain('href="/admin/integrations?tab=confluence"');
        expect(html).toContain('href="/admin/integrations?tab=chatops"');
    });

    it('renders configured GitHub/GitLab dev integrations', () => {
        const html = renderToStaticMarkup(
            <ProjectIntegrationsSection
                project={baseProject}
                canAdminister={true}
                confluenceInstances={[]}
                confluenceSpaceMappings={[]}
                gitlabInstances={[]}
                gitlabRepoMappings={[]}
                chatConnections={[]}
                chatProjectChannels={[]}
                ciAlertReceivers={[]}
                devIntegrations={[
                    {
                        id: 1,
                        provider: 'github',
                        name: 'GitHub Main',
                        repo_filter: 'acme/*',
                        is_active: true,
                    },
                ]}
            />,
        );

        expect(html).toContain('GitHub Main');
        expect(html).toContain('acme/*');
        expect(html).toContain('projects.toolchain.statusActive');
    });

    it('normalizes pasted GitLab HTTPS, SSH, .git, and subpage URLs into group/repo paths', () => {
        expect(normalizeGitLabRepoPath('https://gitlab.example.com/acme-platform/mobile-app')).toBe(
            'acme-platform/mobile-app',
        );
        expect(normalizeGitLabRepoPath('https://gitlab.example.com/acme-platform/mobile-app.git')).toBe(
            'acme-platform/mobile-app',
        );
        expect(normalizeGitLabRepoPath('https://gitlab.example.com/acme-platform/mobile-app/-/tree/main')).toBe(
            'acme-platform/mobile-app',
        );
        expect(normalizeGitLabRepoPath('git@gitlab.example.com:acme-platform/mobile-app.git')).toBe(
            'acme-platform/mobile-app',
        );
        expect(normalizeGitLabRepoPath('acme-platform/mobile-app/')).toBe('acme-platform/mobile-app');
    });

    it('matches a configured GitLab instance from a pasted repository URL', () => {
        const matched = matchGitLabInstanceIdByUrl('https://gitlab.example.com/acme-platform/mobile-app', [
            {
                id: 7,
                organization_id: 1,
                name: 'ACME GitLab',
                base_url: 'https://gitlab.example.com/',
                auth_mode: 'pat',
                has_token: true,
                has_webhook_secret: true,
                oauth_client_id: null,
                has_oauth_client_secret: false,
                oauth_connected: false,
                oauth_expires_at: null,
                custom_ca_pem: null,
                allow_insecure_tls: true,
                ssrf_allowlist: ['gitlab.example.com'],
                is_active: true,
                webhook_url: 'http://localhost:8000/webhooks/gitlab/instance/7',
                last_tested_at: null,
                last_status: 'ok',
                created_at: '2026-12-18T00:00:00Z',
                updated_at: '2026-12-18T00:00:00Z',
            },
        ]);
        expect(matched).toBe('7');
    });
});
