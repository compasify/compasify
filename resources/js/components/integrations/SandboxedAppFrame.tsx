import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { useTranslation } from '@/i18n';
import type { ExtensionSlotKind } from '@/types/integrations';

export interface SandboxedAppContext {
    organizationId: number;
    projectId?: number;
    issueId?: number;
    actorId?: number;
    canEdit?: boolean;
}

export interface SandboxedAppFrameProps {
    appId: string;
    title: string;
    slot: ExtensionSlotKind;
    /** HTTPS origin URL or `ui://` interactive MCP App resource URI */
    resourceUri: string;
    /** Optional pre-fetched safe HTML content for `ui://` interactive tool UI */
    srcDoc?: string;
    context: SandboxedAppContext;
    initialHeight?: number;
    className?: string;
}

interface JsonRpcRequest {
    jsonrpc: '2.0';
    id?: string | number;
    method: string;
    params?: Record<string, unknown>;
}

function readCsrfToken(): string {
    const meta = document.querySelector('meta[name="csrf-token"]')?.getAttribute('content');
    if (meta) return meta;
    const match = document.cookie.match(/(?:^|;\s*)XSRF-TOKEN=([^;]+)/);
    return match ? decodeURIComponent(match[1]) : '';
}

function isAllowedIframeUrl(raw: string): boolean {
    if (raw.startsWith('/') && !raw.startsWith('//')) return true;
    try {
        const parsed = new URL(raw);
        return parsed.protocol === 'https:' || parsed.protocol === 'http:';
    } catch {
        return false;
    }
}

export function SandboxedAppFrame({
    appId,
    title,
    slot,
    resourceUri,
    srcDoc,
    context,
    initialHeight = 280,
    className = '',
}: SandboxedAppFrameProps) {
    const { locale } = useTranslation();
    const iframeRef = useRef<HTMLIFrameElement>(null);
    const [height, setHeight] = useState(Math.max(120, Math.min(720, initialHeight)));
    const [status, setStatus] = useState<'loading' | 'ready' | 'error'>('loading');

    const isUiScheme = resourceUri.startsWith('ui://');
    const iframeSrc = !isUiScheme && isAllowedIframeUrl(resourceUri) ? resourceUri : undefined;
    const iframeSrcDoc = isUiScheme
        ? (srcDoc ??
          `<!doctype html><html lang="${locale}"><head><meta charset="utf-8"><style>body{font-family:system-ui,sans-serif;margin:0;padding:12px;font-size:13px;color:#334155}</style></head><body><div data-ui-resource="${resourceUri.replace(/"/g, '&quot;')}">${title.replace(/</g, '&lt;')}</div></body></html>`)
        : srcDoc;

    useLayoutEffect(() => {
        const element = iframeRef.current;
        if (!element) return;
        const controller = new AbortController();
        const { signal } = controller;
        const channelNonce = crypto.randomUUID();

        const currentTheme = () => (document.documentElement.classList.contains('dark') ? 'dark' : 'light');

        const postToChild = (payload: unknown) => {
            if (signal.aborted) return;
            const win = iframeRef.current?.contentWindow;
            if (!win) return;
            // Sandboxed frames without allow-same-origin have an opaque "null" origin.
            win.postMessage(payload, '*');
        };

        const sendContext = () => {
            postToChild({
                jsonrpc: '2.0',
                method: 'compasify/init',
                params: {
                    nonce: channelNonce,
                    appId,
                    slot,
                    resourceUri,
                    locale,
                    theme: currentTheme(),
                    context,
                },
            });
        };

        const themeObserver = new MutationObserver(() => {
            postToChild({
                jsonrpc: '2.0',
                method: 'compasify/themeChanged',
                params: { nonce: channelNonce, theme: currentTheme() },
            });
        });
        themeObserver.observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });

        element.addEventListener(
            'load',
            () => {
                setStatus('ready');
                sendContext();
            },
            { signal },
        );

        window.addEventListener(
            'message',
            (event: MessageEvent) => {
                if (signal.aborted || event.source !== iframeRef.current?.contentWindow) return;
                const data = event.data as Partial<JsonRpcRequest> | null;
                if (!data || data.jsonrpc !== '2.0' || typeof data.method !== 'string') return;

                if (data.method === 'compasify/resize') {
                    const requested = Number(data.params?.height);
                    if (Number.isFinite(requested)) {
                        setHeight(Math.max(120, Math.min(720, Math.round(requested))));
                    }
                    return;
                }

                if (data.method === 'compasify/invokeTool' && data.id !== undefined) {
                    const projectId = context.projectId;
                    const toolName = typeof data.params?.toolName === 'string' ? data.params.toolName : '';
                    const toolArgs =
                        data.params?.arguments && typeof data.params.arguments === 'object'
                            ? data.params.arguments
                            : {};
                    if (!projectId || !toolName) {
                        postToChild({
                            jsonrpc: '2.0',
                            id: data.id,
                            error: { code: -32602, message: 'Missing projectId or toolName' },
                        });
                        return;
                    }
                    const csrf = readCsrfToken();
                    void fetch(`/projects/${projectId}/apps/tools/invoke`, {
                        method: 'POST',
                        credentials: 'same-origin',
                        headers: {
                            'Content-Type': 'application/json',
                            Accept: 'application/json',
                            ...(csrf ? { 'X-CSRF-TOKEN': csrf, 'X-XSRF-TOKEN': csrf } : {}),
                        },
                        body: JSON.stringify({
                            app_id: appId,
                            tool_name: toolName,
                            arguments: toolArgs,
                            caller_source: 'ui',
                            issue_id: context.issueId,
                        }),
                        signal,
                    })
                        .then(async (res) => {
                            const body = await res.json().catch(() => ({}));
                            if (!res.ok) {
                                postToChild({
                                    jsonrpc: '2.0',
                                    id: data.id,
                                    error: { code: res.status, message: body?.message || 'Tool invocation failed' },
                                });
                            } else {
                                postToChild({ jsonrpc: '2.0', id: data.id, result: body });
                            }
                        })
                        .catch((err: unknown) => {
                            if (signal.aborted) return;
                            postToChild({
                                jsonrpc: '2.0',
                                id: data.id,
                                error: {
                                    code: -32000,
                                    message: err instanceof Error ? err.message : 'Network error',
                                },
                            });
                        });
                }
            },
            { signal },
        );

        return () => {
            controller.abort();
            themeObserver.disconnect();
        };
    }, [appId, context, locale, resourceUri, slot]);

    useEffect(() => {
        if (!iframeSrc && !iframeSrcDoc) {
            setStatus('error');
        }
    }, [iframeSrc, iframeSrcDoc]);

    return (
        <div
            className={`overflow-hidden rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] ${className}`}
            data-testid={`sandboxed-app-${appId}-${slot}`}
        >
            <div className="flex items-center justify-between gap-2 border-b border-[var(--border-subtle)] px-3 py-1.5 text-xs">
                <span className="truncate font-medium text-[var(--text-primary)]">{title}</span>
                <div className="flex items-center gap-1.5">
                    {isUiScheme && (
                        <Badge variant="outline" className="text-[10px]">
                            ui://
                        </Badge>
                    )}
                    <Badge variant="outline" className="text-[10px]">
                        {slot}
                    </Badge>
                </div>
            </div>
            {status === 'error' ? (
                <div className="px-3 py-4 text-xs text-[var(--text-muted)]">
                    {locale === 'vi'
                        ? 'Không thể tải khung ứng dụng an toàn do nguồn không hợp lệ.'
                        : 'Unable to load sandboxed app frame due to an invalid resource URI.'}
                </div>
            ) : (
                <iframe
                    ref={iframeRef}
                    title={title}
                    src={iframeSrc}
                    srcDoc={iframeSrcDoc}
                    sandbox="allow-scripts allow-forms"
                    referrerPolicy="no-referrer"
                    style={{ height: `${height}px` }}
                    className="block w-full border-0 bg-transparent"
                />
            )}
        </div>
    );
}
