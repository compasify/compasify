import type { ReactNode } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vite-plus/test';
import { InlineDatabaseView } from '@/components/docs/InlineDatabaseView';
import { OpenApiInspector, type ParsedOpenApiSpecDto } from '@/components/docs/OpenApiInspector';
import { PublicDocRenderer } from '@/components/docs/PublicDocRenderer';
import { SyncedBlockNode } from '@/components/editor/extensions/SyncedBlockNode';
import { TipTapRenderer } from '@/components/editor/TipTapEditor';
import { TooltipProvider } from '@/components/ui/tooltip';
import { docsRequest } from '@/lib/docsApi';

vi.mock('@laravel/echo-react', () => ({
    echoIsConfigured: () => false,
    echo: () => {
        throw new Error('echo() must not be called when echoIsConfigured() is false');
    },
    useEcho: vi.fn(),
    useEchoPresence: () => ({ channel: () => null }),
}));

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

describe('OpenApiInspector, InlineDatabase, and SyncedBlock Rendering', () => {
    it('renders OpenAPI endpoints, curl example, blocked external refs, strips XSS, and omits Try-it-out proxy', () => {
        const spec: ParsedOpenApiSpecDto = {
            openapi_version: '3.0.3',
            info: {
                title: 'Payments API',
                version: '1.4.0',
                description_html:
                    '<p>Safe <strong>overview</strong><script>alert(1)</script><iframe src="https://evil.test"></iframe></p>',
                description_text: 'Safe overview',
            },
            servers: [{ url: 'https://api.payments.example/v1', description_html: '', description_text: '' }],
            tags: [{ name: 'orders', description_html: '', description_text: '' }],
            endpoints: [
                {
                    id: 'POST:/v1/charges',
                    method: 'POST',
                    path: '/v1/charges',
                    operation_id: 'createCharge',
                    summary: 'Create charge',
                    description_html: '<p>Charge <a href="javascript:alert(2)">link</a></p>',
                    description_text: 'Charge link',
                    deprecated: false,
                    tags: ['orders'],
                    parameters: [
                        {
                            name: 'Idempotency-Key',
                            in: 'header',
                            required: true,
                            deprecated: false,
                            description_html: '<p>Unique key</p>',
                            description_text: 'Unique key',
                            schema: { type: 'string' },
                        },
                    ],
                    request_body: {
                        required: true,
                        description_html: '',
                        description_text: '',
                        content: [
                            {
                                media_type: 'application/json',
                                schema: { external_ref_blocked: 'file:///etc/passwd' },
                            },
                        ],
                    },
                    responses: [
                        {
                            status: '200',
                            description_html: '<p>OK</p>',
                            description_text: 'OK',
                            content: [{ media_type: 'application/json', schema: { type: 'object' } }],
                        },
                    ],
                    curl_example: "curl -X POST 'https://api.payments.example/v1/charges'",
                },
            ],
            schemas: {},
        };

        const html = renderToStaticMarkup(<OpenApiInspector spec={spec} />);
        expect(html).toContain('data-testid="openapi-inspector"');
        expect(html).toContain('Payments API');
        expect(html).toContain('/v1/charges');
        expect(html).toContain('POST');
        expect(html).toContain('200');
        expect(html).toContain('curl -X POST &#x27;https://api.payments.example/v1/charges&#x27;');
        expect(html).toContain('external_ref_blocked');
        expect(html).toContain('file:///etc/passwd');

        const lower = html.toLowerCase();
        expect(lower).not.toContain('<script');
        expect(lower).not.toContain('<iframe');
        expect(lower).not.toContain('javascript:');
        expect(lower).not.toContain('try it out');
    });

    it('renders inlineDatabase, syncedBlock (authorized vs restricted), and openApiBlock safely across internal & public views', () => {
        const doc = {
            type: 'doc',
            content: [
                {
                    type: 'inlineDatabase',
                    attrs: { database_id: 14, view_id: 3 },
                },
                {
                    type: 'syncedBlock',
                    attrs: { sync_group_id: 'sb_open', restricted: false },
                    content: [{ type: 'paragraph', content: [{ type: 'text', text: 'Shared SLA clause' }] }],
                },
                {
                    type: 'syncedBlock',
                    attrs: { sync_group_id: 'sb_secret', restricted: true },
                    content: [{ type: 'paragraph', content: [{ type: 'text', text: 'Should not show' }] }],
                },
                {
                    type: 'openApiBlock',
                    attrs: {
                        source_type: 'url',
                        spec_url: 'https://internal.corp/secret.yaml',
                        title: 'Internal Billing Spec',
                    },
                },
            ],
        };

        const internalHtml = renderToStaticMarkup(
            <TooltipProvider>
                <TipTapRenderer doc={doc} />
            </TooltipProvider>,
        );
        expect(internalHtml).toContain('data-testid="doc-inline-database"');
        expect(internalHtml).toContain('docs.createTypes.database #14');
        expect(internalHtml).toContain('Shared SLA clause');
        expect(internalHtml).toContain('data-restricted="true"');
        expect(internalHtml).toContain('[Restricted Block]');
        expect(internalHtml).not.toContain('Should not show');
        expect(internalHtml).toContain('data-testid="doc-openapi-block"');
        expect(internalHtml).toContain('Internal Billing Spec');

        const publicHtml = renderToStaticMarkup(<PublicDocRenderer doc={doc} />);
        expect(publicHtml).not.toContain('docs.createTypes.database #14');
        expect(publicHtml).not.toContain('Shared SLA clause');
        expect(publicHtml).not.toContain('Should not show');
        expect(publicHtml).not.toContain('https://internal.corp/secret.yaml');
        expect(publicHtml).toContain('Internal Billing Spec');
        expect(publicHtml).toContain('docs.publicReader.restrictedPage');
    });

    it('renders InlineDatabaseView and SyncedBlockNode cleanly without Echo configured and strips javascript:/vbscript: in OpenApi SSR fallback', async () => {
        const dbHtml = renderToStaticMarkup(
            <TooltipProvider>
                <InlineDatabaseView databaseId={14} viewId={3} isEditable={true} />
            </TooltipProvider>,
        );
        expect(dbHtml).toContain('common.loading');
        expect(SyncedBlockNode.name).toBe('syncedBlock');

        const fetchSpy = vi.fn().mockResolvedValue(
            new Response(JSON.stringify({ ok: true }), {
                status: 200,
                headers: { 'Content-Type': 'application/json' },
            }),
        );
        vi.stubGlobal('fetch', fetchSpy);
        try {
            const res = await docsRequest<{ ok: boolean }>('POST', '/docs/databases/14/rows', { cells: {} });
            expect(res.ok).toBe(true);
            const init = fetchSpy.mock.calls[0]?.[1] as RequestInit | undefined;
            const headers = (init?.headers ?? {}) as Record<string, string>;
            expect(headers['X-Socket-ID']).toBeUndefined();
        } finally {
            vi.unstubAllGlobals();
        }

        const spec: ParsedOpenApiSpecDto = {
            openapi_version: '3.0.3',
            info: {
                title: 'XSS Probe API',
                version: '1.0.0',
                description_html:
                    '<p><a href="javascript:alert(1)">BadJS</a> <a href="vbscript:msgbox(1)">BadVBS</a> <a href="https://safe.example/docs">Safe</a><script>alert(9)</script><svg onload="alert(2)">x</svg></p>',
                description_text: 'BadJS BadVBS Safe',
            },
            servers: [],
            tags: [],
            endpoints: [
                {
                    id: 'get:/ping',
                    method: 'GET',
                    path: '/ping',
                    summary: 'Ping',
                    description_html:
                        '<p><a href="vbscript:execute(1)">VbsEndpoint</a><a href="javascript:void(0)">JsEndpoint</a></p>',
                    description_text: 'Ping endpoint',
                    tags: [],
                    deprecated: false,
                    parameters: [],
                    request_body: null,
                    responses: [],
                    curl_example: 'curl -s https://example.com/ping',
                },
            ],
            schemas: {},
        };

        const html = renderToStaticMarkup(<OpenApiInspector spec={spec} />);
        expect(html).not.toContain('javascript:');
        expect(html).not.toContain('vbscript:');
        expect(html).not.toContain('<script');
        expect(html).not.toContain('onload=');
        expect(html).toContain('https://safe.example/docs');
    });
});
