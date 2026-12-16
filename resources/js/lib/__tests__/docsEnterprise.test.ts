import React from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vite-plus/test';

vi.mock('@inertiajs/react', () => ({
    usePage: () => ({ props: { locale: 'en' } }),
    Link: ({ href, children, className }: { href: string; children?: React.ReactNode; className?: string }) =>
        React.createElement('a', { href, className }, children),
}));

import { PublicDocRenderer } from '@/components/docs/PublicDocRenderer';
import {
    docsAnalyticsUrl,
    docsSpaceUrl,
    extractTemplateInputVariables,
    isGuestUser,
    normalizeSpaceKeyInput,
} from '@/lib/docsApi';
import type { SharedAuth } from '@/types/auth';
import type { PageTemplateDto } from '@/types/docs';

describe('Docs enterprise helpers and public renderer leakage guards', () => {
    it('normalizes space keys cleanly to uppercase alphanumeric/dash/underscore up to 32 chars', () => {
        expect(normalizeSpaceKeyInput('  eng platform! ')).toBe('ENG-PLATFORM');
        expect(normalizeSpaceKeyInput('sec_ops/2026')).toBe('SEC_OPS-2026');
        expect(normalizeSpaceKeyInput('---hr---')).toBe('HR');
        expect(normalizeSpaceKeyInput('a'.repeat(45))).toBe('A'.repeat(32));
    });

    it('resolves docsSpaceUrl and docsAnalyticsUrl across workspace, custom, and project spaces', () => {
        expect(docsSpaceUrl({ scope: 'workspace', project: null, key: 'WORKSPACE', is_default: true })).toBe('/docs');
        expect(docsSpaceUrl({ scope: 'workspace', project: null, key: 'ENG', is_default: false })).toBe(
            '/docs/spaces/ENG',
        );
        expect(docsSpaceUrl({ scope: 'workspace', project: null, key: 'SEC OPS' })).toBe('/docs/spaces/SEC%20OPS');
        expect(
            docsSpaceUrl({
                scope: 'project',
                project_id: 42,
                project: { id: 42, key: 'WIKI', name: 'Wiki', avatar_color: '#0C66E4' },
                key: 'WIKI',
            }),
        ).toBe('/projects/42/docs');

        expect(docsAnalyticsUrl({ scope: 'workspace', project: null, key: 'ENG' })).toBe('/docs/spaces/ENG/analytics');
        expect(docsAnalyticsUrl({ scope: 'workspace', project: null })).toBe('/docs/analytics');
    });

    it('detects sandboxed external guests from SharedAuth', () => {
        expect(isGuestUser(null)).toBe(false);
        expect(isGuestUser(undefined)).toBe(false);
        expect(isGuestUser({ isGuest: true } as SharedAuth)).toBe(true);
        expect(
            isGuestUser({
                activeOrganization: { id: 1, name: 'Org', slug: 'org', role: 'guest' },
            } as unknown as SharedAuth),
        ).toBe(true);
        expect(
            isGuestUser({
                isGuest: false,
                activeOrganization: { id: 1, name: 'Org', slug: 'org', role: 'member' },
            } as unknown as SharedAuth),
        ).toBe(false);
    });

    it('extracts deduplicated {{input:...}} variables from template schema or TipTap AST', () => {
        const fromSchema: PageTemplateDto = {
            id: 1,
            slug: 'service-rfc',
            name: 'Service RFC',
            description: null,
            category: 'engineering',
            icon_emoji: null,
            cover_color: null,
            content_json: { type: 'doc', content: [] },
            variables_schema: [
                { key: 'date', name: 'date', kind: 'builtin', required: false },
                { key: 'input:Service Name', name: 'Service Name', kind: 'input', required: true },
                { key: 'input:Owner Team', name: 'Owner Team', kind: 'input', required: false },
            ],
            is_system: false,
            can_delete: true,
        };
        expect(extractTemplateInputVariables(fromSchema)).toEqual([
            { key: 'input:Service Name', name: 'Service Name', kind: 'input', required: true },
            { key: 'input:Owner Team', name: 'Owner Team', kind: 'input', required: false },
        ]);

        const fromAst: PageTemplateDto = {
            id: 2,
            slug: 'fallback-ast',
            name: 'AST Template',
            description: null,
            category: 'custom',
            icon_emoji: null,
            cover_color: null,
            content_json: {
                type: 'doc',
                content: [
                    {
                        type: 'paragraph',
                        content: [
                            { type: 'text', text: 'Service: {{input:Service Name}} on {{date}} in {{space.key}}' },
                        ],
                    },
                    {
                        type: 'bulletList',
                        content: [
                            {
                                type: 'listItem',
                                content: [
                                    {
                                        type: 'paragraph',
                                        content: [
                                            {
                                                type: 'text',
                                                text: 'Repeat {{ input:Service Name }} and {{input:Tier}}',
                                            },
                                        ],
                                    },
                                ],
                            },
                        ],
                    },
                ],
            },
            is_system: false,
            can_delete: true,
        };
        expect(extractTemplateInputVariables(fromAst)).toEqual([
            { key: 'input:Service Name', name: 'Service Name', kind: 'input', required: true },
            { key: 'input:Tier', name: 'Tier', kind: 'input', required: true },
        ]);
    });

    it('PublicDocRenderer strips internal issue metadata, restricted embeds, dynamic macros, and unsafe URLs', () => {
        const html = renderToStaticMarkup(
            React.createElement(PublicDocRenderer, {
                allowedPageUrls: new Map([[101, '/public/docs/tok/pages/101']]),
                doc: {
                    type: 'doc',
                    content: [
                        {
                            type: 'paragraph',
                            content: [
                                {
                                    type: 'issueEmbed',
                                    attrs: {
                                        issue_id: 99,
                                        issue_key: 'PROJ-99',
                                        summary: 'LEAKED_INTERNAL_SUMMARY',
                                        status: 'In Progress',
                                        assignee: { name: 'Secret Assignee', email: 'secret@corp.internal' },
                                    },
                                },
                                {
                                    type: 'pageEmbed',
                                    attrs: {
                                        page_id: 101,
                                        title: 'Public Subpage',
                                    },
                                },
                                {
                                    type: 'pageEmbed',
                                    attrs: {
                                        page_id: 202,
                                        title: 'TOP_SECRET_PRIVATE_PAGE',
                                    },
                                },
                                {
                                    type: 'text',
                                    text: 'Bad JS Link',
                                    marks: [{ type: 'link', attrs: { href: 'javascript:alert(1)' } }],
                                },
                            ],
                        },
                        { type: 'excerptInclude', attrs: { page_id: 202, excerpt_name: 'secret' } },
                        { type: 'contentByLabel', attrs: { labels: ['secret'] } },
                        { type: 'pagePropertiesReport', attrs: { labels: ['secret'] } },
                        { type: 'inlineTasksReport', attrs: { scope: 'all' } },
                        { type: 'image', attrs: { src: 'javascript:alert(2)', alt: 'xss' } },
                    ],
                },
            }),
        );

        expect(html).toContain('PROJ-99');
        expect(html).toContain('public-issue-embed-PROJ-99');
        expect(html).toContain('/public/docs/tok/pages/101');
        expect(html).toContain('Public Subpage');

        expect(html).not.toContain('LEAKED_INTERNAL_SUMMARY');
        expect(html).not.toContain('In Progress');
        expect(html).not.toContain('Secret Assignee');
        expect(html).not.toContain('secret@corp.internal');
        expect(html).not.toContain('TOP_SECRET_PRIVATE_PAGE');
        expect(html).not.toContain('javascript:');
    });
});
