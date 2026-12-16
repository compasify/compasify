import { Check, ChevronDown, ChevronRight, Copy, FileCode2, Search, Server } from 'lucide-react';
import { useMemo, useState } from 'react';
import { toast } from 'sonner';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { useTranslation } from '@/i18n';

export interface OpenApiInfoDto {
    title: string;
    version: string;
    description_html: string;
    description_text: string;
    terms_of_service?: string | null;
    contact_name?: string | null;
    contact_url?: string | null;
    license_name?: string | null;
    license_url?: string | null;
}

export interface OpenApiServerDto {
    url: string;
    description_html: string;
    description_text: string;
}

export interface OpenApiTagDto {
    name: string;
    description_html: string;
    description_text: string;
}

export interface OpenApiParameterDto {
    name: string;
    in: string;
    required: boolean;
    deprecated: boolean;
    description_html: string;
    description_text: string;
    schema: Record<string, unknown>;
}

export interface OpenApiMediaTypeDto {
    media_type: string;
    schema: Record<string, unknown>;
    example?: unknown;
}

export interface OpenApiRequestBodyDto {
    required: boolean;
    description_html: string;
    description_text: string;
    content: OpenApiMediaTypeDto[];
}

export interface OpenApiResponseDto {
    status: string;
    description_html: string;
    description_text: string;
    content: OpenApiMediaTypeDto[];
}

export interface OpenApiEndpointDto {
    id: string;
    method: string;
    path: string;
    operation_id?: string | null;
    summary?: string | null;
    summary_html?: string | null;
    description_html: string;
    description_text: string;
    deprecated: boolean;
    tags: string[];
    parameters: OpenApiParameterDto[];
    request_body?: OpenApiRequestBodyDto | null;
    responses: OpenApiResponseDto[];
    curl_example: string;
}

export interface ParsedOpenApiSpecDto {
    openapi_version: string;
    info: OpenApiInfoDto;
    servers: OpenApiServerDto[];
    tags: OpenApiTagDto[];
    endpoints: OpenApiEndpointDto[];
    schemas: Record<string, Record<string, unknown>>;
}

function methodBadgeClass(method: string): string {
    switch (method.toUpperCase()) {
        case 'GET':
            return 'bg-sky-500/15 text-sky-700 dark:text-sky-300 border-sky-500/30';
        case 'POST':
            return 'bg-emerald-500/15 text-emerald-700 dark:text-emerald-300 border-emerald-500/30';
        case 'PUT':
        case 'PATCH':
            return 'bg-amber-500/15 text-amber-700 dark:text-amber-300 border-amber-500/30';
        case 'DELETE':
            return 'bg-rose-500/15 text-rose-700 dark:text-rose-300 border-rose-500/30';
        default:
            return 'bg-[var(--bg-subtle)] text-[var(--text-secondary)] border-[var(--border-default)]';
    }
}

const ALLOWED_TAGS = new Set([
    'P',
    'BR',
    'STRONG',
    'B',
    'EM',
    'I',
    'U',
    'S',
    'CODE',
    'PRE',
    'UL',
    'OL',
    'LI',
    'BLOCKQUOTE',
    'A',
    'H1',
    'H2',
    'H3',
    'H4',
    'H5',
    'H6',
    'TABLE',
    'THEAD',
    'TBODY',
    'TR',
    'TH',
    'TD',
    'HR',
    'SPAN',
]);

function sanitizeDefenseInDepthHtml(rawHtml: string): string {
    if (!rawHtml) return '';
    if (typeof DOMParser === 'undefined') {
        return rawHtml
            .replace(/<script[\s\S]*?>[\s\S]*?<\/script>/gi, '')
            .replace(/<iframe[\s\S]*?>[\s\S]*?<\/iframe>/gi, '')
            .replace(/<svg[\s\S]*?>[\s\S]*?<\/svg>/gi, '')
            .replace(/\son[a-z]+\s*=\s*(?:(['"])[\s\S]*?\1|[^\s>]+)/gi, '')
            .replace(
                /\s(?:href|src)\s*=\s*(?:"\s*(?:javascript\s*:|vbscript\s*:|data\s*:\s*text\/html)[^"]*"|'\s*(?:javascript\s*:|vbscript\s*:|data\s*:\s*text\/html)[^']*'|(?:\s*(?:javascript\s*:|vbscript\s*:|data\s*:\s*text\/html)[^\s>]*))/gi,
                '',
            );
    }
    const doc = new DOMParser().parseFromString(rawHtml, 'text/html');
    const cleanNode = (node: globalThis.Node) => {
        const children = Array.from(node.childNodes);
        for (const child of children) {
            if (child.nodeType === 1) {
                const el = child as Element;
                const tag = el.tagName.toUpperCase();
                if (!ALLOWED_TAGS.has(tag)) {
                    el.remove();
                    continue;
                }
                for (const attr of Array.from(el.attributes)) {
                    const name = attr.name.toLowerCase();
                    if (name.startsWith('on') || name === 'style') {
                        el.removeAttribute(attr.name);
                        continue;
                    }
                    if (tag === 'A' && name === 'href') {
                        const val = attr.value.trim().toLowerCase();
                        if (
                            !val.startsWith('http://') &&
                            !val.startsWith('https://') &&
                            !val.startsWith('/') &&
                            !val.startsWith('#')
                        ) {
                            el.removeAttribute(attr.name);
                        } else {
                            el.setAttribute('rel', 'noopener noreferrer');
                            el.setAttribute('target', '_blank');
                        }
                    } else if (tag !== 'A' || (name !== 'rel' && name !== 'target')) {
                        el.removeAttribute(attr.name);
                    }
                }
                cleanNode(el);
            }
        }
    };
    cleanNode(doc.body);
    return doc.body.innerHTML;
}

function SanitizedHtmlBlock({ html, fallbackText }: { html: string; fallbackText?: string }) {
    const safeHtml = useMemo(() => sanitizeDefenseInDepthHtml(html), [html]);
    if (!safeHtml && !fallbackText) return null;
    if (!safeHtml) {
        return <p className="text-xs text-[var(--text-secondary)]">{fallbackText}</p>;
    }
    return (
        <div
            className="prose prose-sm max-w-none text-xs text-[var(--text-secondary)] dark:prose-invert [&_code]:rounded [&_code]:bg-[var(--bg-subtle)] [&_code]:px-1 [&_code]:py-0.5 [&_p]:my-1"
            dangerouslySetInnerHTML={{ __html: safeHtml }}
        />
    );
}

function formatSchemaSummary(schema: Record<string, unknown> | undefined): string {
    if (!schema) return 'any';
    if (typeof schema.external_ref_blocked === 'string') {
        return `[External ref blocked: ${schema.external_ref_blocked}]`;
    }
    const t = typeof schema.type === 'string' ? schema.type : '';
    const fmt = typeof schema.format === 'string' ? ` (${schema.format})` : '';
    if (t === 'array' && schema.items && typeof schema.items === 'object') {
        return `array<${formatSchemaSummary(schema.items as Record<string, unknown>)}>`;
    }
    return t ? `${t}${fmt}` : 'object';
}

export function OpenApiInspector({ spec }: { spec: ParsedOpenApiSpecDto }) {
    const { t } = useTranslation();
    const [search, setSearch] = useState('');
    const [expandedIds, setExpandedIds] = useState<Record<string, boolean>>(() => {
        const first = spec.endpoints[0]?.id;
        return first ? { [first]: true } : {};
    });
    const [copiedId, setCopiedId] = useState<string | null>(null);

    const filteredEndpoints = useMemo(() => {
        const q = search.trim().toLowerCase();
        if (!q) return spec.endpoints;
        return spec.endpoints.filter(
            (ep) =>
                ep.path.toLowerCase().includes(q) ||
                ep.method.toLowerCase().includes(q) ||
                (ep.summary ?? '').toLowerCase().includes(q) ||
                ep.tags.some((tag) => tag.toLowerCase().includes(q)),
        );
    }, [spec.endpoints, search]);

    const schemaEntries = useMemo(() => Object.entries(spec.schemas ?? {}), [spec.schemas]);

    const toggleEndpoint = (id: string) => {
        setExpandedIds((prev) => ({ ...prev, [id]: !prev[id] }));
    };

    const handleCopyCurl = (ep: OpenApiEndpointDto) => {
        void navigator.clipboard?.writeText(ep.curl_example).then(() => {
            setCopiedId(ep.id);
            toast.success(t('docs.openapi.curlCopied'));
            window.setTimeout(() => setCopiedId((cur) => (cur === ep.id ? null : cur)), 1500);
        });
    };

    return (
        <div
            data-testid="openapi-inspector"
            className="divide-y divide-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-primary)]"
        >
            {/* API overview */}
            <div className="space-y-2 p-3.5">
                <div className="flex flex-wrap items-center justify-between gap-2">
                    <div className="flex flex-wrap items-center gap-2">
                        <h3 className="text-sm font-semibold text-[var(--text-primary)]">{spec.info.title}</h3>
                        <Badge variant="primary" className="font-mono text-[10px]">
                            v{spec.info.version}
                        </Badge>
                        <Badge variant="outline" className="font-mono text-[10px]">
                            OpenAPI {spec.openapi_version}
                        </Badge>
                    </div>
                    <span className="text-[11px] text-[var(--text-muted)]">
                        {t('docs.openapi.endpointsCount', { count: spec.endpoints.length })}
                    </span>
                </div>

                {(spec.info.description_html || spec.info.description_text) && (
                    <SanitizedHtmlBlock html={spec.info.description_html} fallbackText={spec.info.description_text} />
                )}

                {spec.servers.length > 0 && (
                    <div className="flex flex-wrap items-center gap-1.5 pt-1">
                        <Server className="h-3 w-3 text-[var(--text-muted)]" />
                        {spec.servers.map((srv, idx) => (
                            <Badge key={idx} variant="default" className="font-mono text-[10px] font-normal">
                                {srv.url}
                            </Badge>
                        ))}
                    </div>
                )}
            </div>

            {/* Endpoints & Schemas tabs */}
            <Tabs defaultValue="endpoints" className="p-3">
                <div className="flex flex-wrap items-center justify-between gap-2">
                    <TabsList>
                        <TabsTrigger value="endpoints" className="text-xs">
                            {t('docs.openapi.endpointsTab')} ({spec.endpoints.length})
                        </TabsTrigger>
                        {schemaEntries.length > 0 && (
                            <TabsTrigger value="schemas" className="text-xs">
                                {t('docs.openapi.schemasTab')} ({schemaEntries.length})
                            </TabsTrigger>
                        )}
                    </TabsList>

                    <div className="relative w-56">
                        <Search className="pointer-events-none absolute top-1/2 left-2.5 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-muted)]" />
                        <Input
                            value={search}
                            onChange={(e) => setSearch(e.target.value)}
                            placeholder={t('docs.openapi.searchEndpoints')}
                            className="h-7 pl-8 text-xs"
                        />
                    </div>
                </div>

                <TabsContent value="endpoints" className="mt-3 space-y-2">
                    {filteredEndpoints.length === 0 ? (
                        <div className="rounded-md border border-dashed border-[var(--border-default)] px-3 py-4 text-center text-xs text-[var(--text-muted)]">
                            {t('docs.openapi.noEndpoints')}
                        </div>
                    ) : (
                        filteredEndpoints.map((ep) => {
                            const isOpen = Boolean(expandedIds[ep.id]);
                            return (
                                <div
                                    key={ep.id}
                                    data-testid={`openapi-endpoint-${ep.id}`}
                                    className="overflow-hidden rounded-md border border-[var(--border-default)] bg-[var(--bg-canvas)]"
                                >
                                    <button
                                        type="button"
                                        onClick={() => toggleEndpoint(ep.id)}
                                        className="flex w-full cursor-pointer items-center justify-between gap-2 px-3 py-2 text-left transition-colors hover:bg-[var(--bg-hover)]/50"
                                    >
                                        <div className="flex min-w-0 flex-1 items-center gap-2">
                                            {isOpen ? (
                                                <ChevronDown className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                                            ) : (
                                                <ChevronRight className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                                            )}
                                            <span
                                                className={`inline-flex w-16 shrink-0 items-center justify-center rounded border px-1.5 py-0.5 font-mono text-[10px] font-bold uppercase ${methodBadgeClass(ep.method)}`}
                                            >
                                                {ep.method}
                                            </span>
                                            <span
                                                className={`truncate font-mono text-xs font-semibold ${ep.deprecated ? 'line-through text-[var(--text-muted)]' : 'text-[var(--text-primary)]'}`}
                                            >
                                                {ep.path}
                                            </span>
                                            {ep.summary && (
                                                <span className="hidden truncate text-xs text-[var(--text-secondary)] sm:inline">
                                                    — {ep.summary}
                                                </span>
                                            )}
                                        </div>
                                        <div className="flex shrink-0 items-center gap-1">
                                            {ep.tags.slice(0, 2).map((tag) => (
                                                <Badge key={tag} variant="default" className="text-[10px]">
                                                    {tag}
                                                </Badge>
                                            ))}
                                        </div>
                                    </button>

                                    {isOpen && (
                                        <div className="space-y-3 border-t border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3">
                                            {(ep.description_html || ep.description_text) && (
                                                <SanitizedHtmlBlock
                                                    html={ep.description_html}
                                                    fallbackText={ep.description_text}
                                                />
                                            )}

                                            {ep.parameters.length > 0 && (
                                                <div className="space-y-1.5">
                                                    <div className="text-[11px] font-semibold uppercase tracking-wide text-[var(--text-secondary)]">
                                                        {t('docs.openapi.parameters')}
                                                    </div>
                                                    <div className="overflow-x-auto rounded border border-[var(--border-subtle)]">
                                                        <table className="w-full border-collapse text-xs">
                                                            <thead>
                                                                <tr className="border-b border-[var(--border-subtle)] bg-[var(--bg-subtle)]/60 text-left text-[11px] text-[var(--text-secondary)]">
                                                                    <th className="px-2.5 py-1.5">
                                                                        {t('docs.openapi.paramName')}
                                                                    </th>
                                                                    <th className="px-2.5 py-1.5">
                                                                        {t('docs.openapi.paramIn')}
                                                                    </th>
                                                                    <th className="px-2.5 py-1.5">
                                                                        {t('docs.openapi.paramType')}
                                                                    </th>
                                                                    <th className="px-2.5 py-1.5">
                                                                        {t('docs.openapi.description')}
                                                                    </th>
                                                                </tr>
                                                            </thead>
                                                            <tbody className="divide-y divide-[var(--border-subtle)]">
                                                                {ep.parameters.map((p, idx) => (
                                                                    <tr key={`${p.in}-${p.name}-${idx}`}>
                                                                        <td className="px-2.5 py-1.5 font-mono font-semibold">
                                                                            {p.name}
                                                                            {p.required && (
                                                                                <span className="ml-1 text-[var(--danger-fg)]">
                                                                                    *
                                                                                </span>
                                                                            )}
                                                                        </td>
                                                                        <td className="px-2.5 py-1.5">
                                                                            <Badge
                                                                                variant="outline"
                                                                                className="text-[10px]"
                                                                            >
                                                                                {p.in}
                                                                            </Badge>
                                                                        </td>
                                                                        <td className="px-2.5 py-1.5 font-mono text-[11px] text-[var(--text-secondary)]">
                                                                            {formatSchemaSummary(p.schema)}
                                                                        </td>
                                                                        <td className="px-2.5 py-1.5">
                                                                            <SanitizedHtmlBlock
                                                                                html={p.description_html}
                                                                                fallbackText={p.description_text}
                                                                            />
                                                                        </td>
                                                                    </tr>
                                                                ))}
                                                            </tbody>
                                                        </table>
                                                    </div>
                                                </div>
                                            )}

                                            {ep.request_body && (
                                                <div className="space-y-1.5">
                                                    <div className="text-[11px] font-semibold uppercase tracking-wide text-[var(--text-secondary)]">
                                                        {t('docs.openapi.requestBody')}
                                                        {ep.request_body.required && (
                                                            <span className="ml-1 text-[var(--danger-fg)]">*</span>
                                                        )}
                                                    </div>
                                                    {(ep.request_body.description_html ||
                                                        ep.request_body.description_text) && (
                                                        <SanitizedHtmlBlock
                                                            html={ep.request_body.description_html}
                                                            fallbackText={ep.request_body.description_text}
                                                        />
                                                    )}
                                                    {ep.request_body.content.map((media) => (
                                                        <div
                                                            key={media.media_type}
                                                            className="rounded border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-2"
                                                        >
                                                            <div className="mb-1 font-mono text-[11px] font-semibold text-[var(--accent-fg)]">
                                                                {media.media_type}
                                                            </div>
                                                            <pre className="max-h-48 overflow-auto font-mono text-[11px] text-[var(--text-secondary)]">
                                                                {JSON.stringify(media.schema, null, 2)}
                                                            </pre>
                                                        </div>
                                                    ))}
                                                </div>
                                            )}

                                            {ep.responses.length > 0 && (
                                                <div className="space-y-1.5">
                                                    <div className="text-[11px] font-semibold uppercase tracking-wide text-[var(--text-secondary)]">
                                                        {t('docs.openapi.responses')}
                                                    </div>
                                                    <div className="space-y-1.5">
                                                        {ep.responses.map((resp) => (
                                                            <div
                                                                key={resp.status}
                                                                className="rounded border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-2"
                                                            >
                                                                <div className="flex items-center gap-2">
                                                                    <Badge
                                                                        variant={
                                                                            resp.status.startsWith('2')
                                                                                ? 'success'
                                                                                : 'default'
                                                                        }
                                                                        className="font-mono text-[10px]"
                                                                    >
                                                                        {resp.status}
                                                                    </Badge>
                                                                    <SanitizedHtmlBlock
                                                                        html={resp.description_html}
                                                                        fallbackText={resp.description_text}
                                                                    />
                                                                </div>
                                                                {resp.content.map((media) => (
                                                                    <pre
                                                                        key={media.media_type}
                                                                        className="mt-1.5 max-h-40 overflow-auto rounded bg-[var(--bg-subtle)] p-2 font-mono text-[11px] text-[var(--text-secondary)]"
                                                                    >
                                                                        {JSON.stringify(media.schema, null, 2)}
                                                                    </pre>
                                                                ))}
                                                            </div>
                                                        ))}
                                                    </div>
                                                </div>
                                            )}

                                            {/* Read-only curl copy (no Try-It-Out proxy) */}
                                            <div className="space-y-1">
                                                <div className="flex items-center justify-between">
                                                    <span className="text-[11px] font-semibold uppercase tracking-wide text-[var(--text-secondary)]">
                                                        {t('docs.openapi.curlExample')}
                                                    </span>
                                                    <Button
                                                        type="button"
                                                        variant="ghost"
                                                        size="sm"
                                                        className="h-6 gap-1 px-2 text-[11px]"
                                                        onClick={() => handleCopyCurl(ep)}
                                                        data-testid={`copy-curl-${ep.id}`}
                                                    >
                                                        {copiedId === ep.id ? (
                                                            <Check className="h-3 w-3 text-[var(--success-fg)]" />
                                                        ) : (
                                                            <Copy className="h-3 w-3" />
                                                        )}
                                                        <span>
                                                            {copiedId === ep.id
                                                                ? t('docs.editor.codeCopied')
                                                                : t('docs.openapi.copyCurl')}
                                                        </span>
                                                    </Button>
                                                </div>
                                                <pre className="overflow-x-auto rounded border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-2.5 font-mono text-[11px] text-[var(--text-primary)]">
                                                    <code>{ep.curl_example}</code>
                                                </pre>
                                            </div>
                                        </div>
                                    )}
                                </div>
                            );
                        })
                    )}
                </TabsContent>

                {schemaEntries.length > 0 && (
                    <TabsContent value="schemas" className="mt-3 space-y-2">
                        {schemaEntries.map(([name, schema]) => (
                            <div
                                key={name}
                                className="rounded-md border border-[var(--border-default)] bg-[var(--bg-canvas)] p-2.5"
                            >
                                <div className="mb-1.5 flex items-center gap-1.5">
                                    <FileCode2 className="h-3.5 w-3.5 text-[var(--accent-fg)]" />
                                    <span className="font-mono text-xs font-semibold">{name}</span>
                                </div>
                                {typeof schema.description_html === 'string' && (
                                    <SanitizedHtmlBlock
                                        html={schema.description_html}
                                        fallbackText={typeof schema.description === 'string' ? schema.description : ''}
                                    />
                                )}
                                <pre className="mt-1.5 max-h-60 overflow-auto rounded bg-[var(--bg-subtle)] p-2 font-mono text-[11px] text-[var(--text-secondary)]">
                                    {JSON.stringify(schema, null, 2)}
                                </pre>
                            </div>
                        ))}
                    </TabsContent>
                )}
            </Tabs>
        </div>
    );
}
