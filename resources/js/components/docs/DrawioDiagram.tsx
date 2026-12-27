import { AlertTriangle, Download, Maximize2, Workflow } from 'lucide-react';
import { type ReactNode, useEffect, useRef, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogTitle } from '@/components/ui/dialog';
import { useIsDarkTheme } from '@/hooks/useIsDarkTheme';
import { useTranslation } from '@/i18n';
import { cleanDrawioTitle } from '@/lib/drawio';

const ASSETS = '/vendor/drawio/';
const VIEWER_SCRIPTS = [`${ASSETS}viewer-static.min.js`, `${ASSETS}frame.js`];

/**
 * The sandboxed frame has no origin and its policy allows no requests at all, so a diagram can neither reach
 * our pages nor any other host. The page loads the viewer and its icons and hands them to the frame instead.
 */
const FRAME_HTML = `<!doctype html><html><head><meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:; font-src data:">
<style>html,body{margin:0;background:transparent;font-family:system-ui,sans-serif}#diagram{max-width:100%}</style></head>
<body><div id="diagram"></div><script>
addEventListener('message', function boot(event) {
    if (event.source !== parent || !event.data || event.data.type !== 'boot') return;
    removeEventListener('message', boot);
    var script = document.createElement('script');
    script.textContent = event.data.script;
    document.body.append(script);
});
</script></body></html>`;

const texts = new Map<string, Promise<string>>();

function loadText(url: string): Promise<string> {
    const known = texts.get(url);
    if (known) return known;
    const loading = fetch(url).then((res) => {
        if (!res.ok) throw new Error(`${url}: ${res.status}`);
        return res.text();
    });
    texts.set(url, loading);
    loading.catch(() => texts.delete(url));
    return loading;
}

const loadViewerScript = () => Promise.all(VIEWER_SCRIPTS.map(loadText)).then((sources) => sources.join('\n;\n'));

async function loadIcon(path: string): Promise<[string, string] | null> {
    // The path comes from the diagram: keep it inside the icon folder.
    if (!/^img\/[^?#\\]+\.(?:svg|png)$/i.test(path) || /(?:^|\/)(?:\.|%2e){1,2}(?:\/|$)/i.test(path)) return null;
    const res = await fetch(`${ASSETS}${path}`).catch(() => null);
    if (!res?.ok) return null;
    const blob = await res.blob();
    if (!blob.type.startsWith('image/')) return null;
    return new Promise((resolve) => {
        const reader = new FileReader();
        reader.onload = () => resolve([path, reader.result as string]);
        reader.onerror = () => resolve(null);
        reader.readAsDataURL(blob);
    });
}

const MIN_HEIGHT = 120;
const MAX_HEIGHT = 4000;

export function DrawioDiagramView({
    xml,
    title = '',
    fullscreen = false,
    onOpen,
    onEscape,
}: {
    xml: string;
    title?: string;
    fullscreen?: boolean;
    onOpen?: () => void;
    onEscape?: () => void;
}) {
    const { t } = useTranslation();
    const isDark = useIsDarkTheme();
    const frameRef = useRef<HTMLIFrameElement>(null);
    const [frameHtml, setFrameHtml] = useState<string>();
    const [ready, setReady] = useState(false);
    const [failed, setFailed] = useState(false);
    const [height, setHeight] = useState(MIN_HEIGHT);
    const handlers = useRef({ onOpen, onEscape });
    useEffect(() => {
        handlers.current = { onOpen, onEscape };
    });

    useEffect(() => {
        const onMessage = (event: MessageEvent) => {
            if (event.source !== frameRef.current?.contentWindow || event.data?.source !== 'drawio-frame') return;
            if (event.data.type === 'ready') setReady(true);
            if (event.data.type === 'rendered') setFailed(false);
            if (event.data.type === 'error') setFailed(true);
            if (event.data.type === 'open') handlers.current.onOpen?.();
            if (event.data.type === 'escape') handlers.current.onEscape?.();
            const reply = (message: object) => (event.source as Window).postMessage(message, '*');
            if (event.data.type === 'needs-stencils') {
                // Without its icons the diagram still shows plain shapes and labels.
                loadText(`${ASSETS}stencils.min.js`).then(
                    (script) => reply({ type: 'stencils', script }),
                    () => {},
                );
            }
            if (event.data.type === 'needs-images' && Array.isArray(event.data.paths)) {
                void Promise.all(event.data.paths.map((path: unknown) => loadIcon(String(path)))).then((icons) =>
                    reply({ type: 'images', images: Object.fromEntries(icons.filter((icon) => icon !== null)) }),
                );
            }
            if (event.data.type === 'height' && Number.isFinite(event.data.height)) {
                setHeight(Math.min(MAX_HEIGHT, Math.max(MIN_HEIGHT, event.data.height)));
            }
        };
        window.addEventListener('message', onMessage);
        setFrameHtml(FRAME_HTML);
        return () => window.removeEventListener('message', onMessage);
    }, []);

    useEffect(() => {
        if (!ready || !xml) return;
        // The sandboxed frame has no origin of its own, so the message cannot name one.
        frameRef.current?.contentWindow?.postMessage({ type: 'render', xml, dark: isDark, fullscreen }, '*');
    }, [ready, xml, isDark, fullscreen]);

    const bootFrame = () => {
        if (!frameHtml) return;
        // Moving the block in the editor reloads the frame, which then starts over.
        setReady(false);
        const target = frameRef.current?.contentWindow;
        loadViewerScript().then(
            (script) => target?.postMessage({ type: 'boot', script }, '*'),
            () => setFailed(true),
        );
    };

    return (
        <>
            {failed && (
                <div
                    role="alert"
                    className="flex items-center gap-2 rounded-md bg-[var(--danger-bg)] px-3 py-2 text-xs text-[var(--danger-fg)]"
                >
                    <AlertTriangle className="h-3.5 w-3.5 shrink-0" />
                    {t('docs.editor.drawioError')}
                </div>
            )}
            <iframe
                ref={frameRef}
                srcDoc={frameHtml}
                onLoad={bootFrame}
                title={title || t('docs.editor.drawioBadge')}
                sandbox="allow-scripts allow-popups allow-popups-to-escape-sandbox"
                data-testid="drawio-frame"
                className={`block w-full border-0 ${failed ? 'hidden' : ''}`}
                style={{ height: fullscreen ? '100%' : height, colorScheme: isDark ? 'dark' : 'light' }}
            />
        </>
    );
}

function downloadDiagram(xml: string, title: string) {
    const url = URL.createObjectURL(new Blob([xml], { type: 'application/xml' }));
    const link = document.createElement('a');
    link.href = url;
    link.download = `${title.replace(/[\\/:*?"<>|]/g, '-') || 'diagram'}.drawio`;
    link.click();
    window.setTimeout(() => URL.revokeObjectURL(url), 1000);
}

export function DrawioCard({ xml, title, actions }: { xml: string; title: string; actions?: ReactNode }) {
    const { t } = useTranslation();
    const [open, setOpen] = useState(false);
    const name = title || t('docs.editor.drawioBadge');
    return (
        <div
            data-testid="doc-drawio-block"
            className="overflow-hidden rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)]"
        >
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-1.5">
                <div className="flex min-w-0 items-center gap-1.5 text-xs font-semibold text-[var(--text-secondary)]">
                    <Workflow className="h-3.5 w-3.5 shrink-0 text-[var(--accent-fg)]" />
                    <span className="truncate">{name}</span>
                </div>
                <div className="flex items-center gap-1">
                    {xml && (
                        <Button
                            type="button"
                            variant="ghost"
                            size="sm"
                            className="h-6 gap-1 px-2 text-[11px]"
                            onClick={() => setOpen(true)}
                        >
                            <Maximize2 className="h-3 w-3" />
                            {t('docs.editor.drawioFullscreen')}
                        </Button>
                    )}
                    {xml && (
                        <Button
                            type="button"
                            variant="ghost"
                            size="sm"
                            className="h-6 gap-1 px-2 text-[11px]"
                            onClick={() => downloadDiagram(xml, title)}
                        >
                            <Download className="h-3 w-3" />
                            {t('docs.editor.drawioDownload')}
                        </Button>
                    )}
                    {actions}
                </div>
            </div>
            <div className="p-3">
                {xml ? (
                    <DrawioDiagramView xml={xml} title={title} onOpen={() => setOpen(true)} />
                ) : (
                    <p className="py-6 text-center text-xs text-[var(--text-muted)]">{t('docs.editor.drawioEmpty')}</p>
                )}
            </div>
            <Dialog open={open} onOpenChange={setOpen}>
                <DialogContent
                    aria-describedby={undefined}
                    data-testid="drawio-fullscreen"
                    className="flex h-[calc(100dvh-2rem)] max-w-[calc(100%-2rem)] flex-col gap-3 p-4"
                >
                    <DialogTitle className="truncate pr-10 text-base">{name}</DialogTitle>
                    <div className="min-h-0 flex-1 overflow-hidden rounded-md bg-[var(--bg-surface)]">
                        <DrawioDiagramView xml={xml} title={name} fullscreen onEscape={() => setOpen(false)} />
                    </div>
                </DialogContent>
            </Dialog>
        </div>
    );
}

export function RenderedDrawioBlock({ attrs }: { attrs?: Record<string, unknown> | null }) {
    return (
        <div className="my-3">
            <DrawioCard xml={typeof attrs?.xml === 'string' ? attrs.xml : ''} title={cleanDrawioTitle(attrs?.title)} />
        </div>
    );
}
