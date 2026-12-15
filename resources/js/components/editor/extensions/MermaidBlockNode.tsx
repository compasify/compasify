import { mergeAttributes, Node, type NodeViewProps, NodeViewWrapper, ReactNodeViewRenderer } from '@tiptap/react';
import { AlertTriangle, Check, Code2, Copy, Eye, GitBranch, Columns2, Trash2 } from 'lucide-react';
import { useEffect, useId, useRef, useState } from 'react';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';

export type MermaidViewMode = 'preview' | 'code' | 'split';

export function normalizeMermaidViewMode(raw: unknown): MermaidViewMode {
    if (raw === 'code' || raw === 'split' || raw === 'preview') return raw;
    return 'preview';
}

export function useIsDarkTheme(): boolean {
    const [isDark, setIsDark] = useState<boolean>(() =>
        typeof document !== 'undefined' ? document.documentElement.classList.contains('dark') : false,
    );

    useEffect(() => {
        if (typeof document === 'undefined') return;
        const root = document.documentElement;
        const sync = () => setIsDark(root.classList.contains('dark'));
        sync();
        const observer = new MutationObserver(sync);
        observer.observe(root, { attributes: true, attributeFilter: ['class'] });
        return () => observer.disconnect();
    }, []);

    return isDark;
}

export function MermaidDiagramView({ code, className = '' }: { code: string; className?: string }) {
    const { t } = useTranslation();
    const isDark = useIsDarkTheme();
    const reactId = useId();
    const containerRef = useRef<HTMLDivElement>(null);
    const seqRef = useRef(0);
    const [loading, setLoading] = useState(false);
    const [error, setError] = useState<string | null>(null);

    useEffect(() => {
        const trimmed = code.trim();
        if (!trimmed) {
            setError(null);
            setLoading(false);
            if (containerRef.current) containerRef.current.innerHTML = '';
            return;
        }

        let cancelled = false;
        const seq = ++seqRef.current;
        const safePrefix = reactId.replace(/[^a-zA-Z0-9_-]/g, '') || 'mmd';
        const renderId = `mermaid-${safePrefix}-${seq}`;

        const timer = window.setTimeout(() => {
            setLoading(true);
            void import('mermaid')
                .then(async ({ default: mermaid }) => {
                    if (cancelled) return;
                    mermaid.initialize({
                        startOnLoad: false,
                        securityLevel: 'strict',
                        theme: isDark ? 'dark' : 'default',
                    });
                    const { svg, bindFunctions } = await mermaid.render(renderId, trimmed);
                    if (cancelled || seq !== seqRef.current) return;
                    setError(null);
                    if (containerRef.current) {
                        containerRef.current.innerHTML = svg;
                        bindFunctions?.(containerRef.current);
                    }
                })
                .catch((err: unknown) => {
                    if (cancelled || seq !== seqRef.current) return;
                    const orphan = document.getElementById(renderId) ?? document.getElementById(`d${renderId}`);
                    orphan?.remove();
                    const msg = err instanceof Error ? err.message : String(err);
                    setError(msg || t('docs.editor.mermaidError'));
                })
                .finally(() => {
                    if (!cancelled && seq === seqRef.current) {
                        setLoading(false);
                    }
                });
        }, 120);

        return () => {
            cancelled = true;
            window.clearTimeout(timer);
        };
    }, [code, isDark, reactId, t]);

    if (!code.trim()) {
        return (
            <div className={`flex items-center justify-center py-6 text-xs text-[var(--text-muted)] ${className}`}>
                <span className="font-mono">{t('docs.editor.mermaidPlaceholder')}</span>
            </div>
        );
    }

    return (
        <div className={`relative min-h-[3.5rem] ${className}`}>
            {error && (
                <div
                    role="alert"
                    data-testid="mermaid-error"
                    className="mb-2 flex items-start gap-2 rounded-md border border-red-500/30 bg-[var(--danger-bg)] px-3 py-2 text-xs text-[var(--danger-fg)]"
                >
                    <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                    <div className="min-w-0 flex-1">
                        <p className="font-semibold">{t('docs.editor.mermaidError')}</p>
                        <p className="mt-0.5 break-words font-mono text-[11px] opacity-90">{error}</p>
                    </div>
                </div>
            )}
            {loading && !containerRef.current?.innerHTML && (
                <div className="py-4 text-center text-xs text-[var(--text-muted)]">{t('common.loading')}</div>
            )}
            <div
                ref={containerRef}
                data-testid="mermaid-svg-container"
                className={`flex items-center justify-center overflow-x-auto [&_svg]:max-w-full ${error ? 'hidden' : ''}`}
            />
        </div>
    );
}

function MermaidBlockView({ node, updateAttributes, editor, deleteNode }: NodeViewProps) {
    const { t } = useTranslation();
    const code = String(node.attrs.code ?? '');
    const viewMode = normalizeMermaidViewMode(node.attrs.view_mode);
    const [copied, setCopied] = useState(false);
    const [readOnlyShowCode, setReadOnlyShowCode] = useState(false);

    const handleCopy = () => {
        if (!code) return;
        void navigator.clipboard?.writeText(code).then(() => {
            setCopied(true);
            window.setTimeout(() => setCopied(false), 1500);
        });
    };

    const effectiveMode: MermaidViewMode = editor.isEditable
        ? !code.trim() && viewMode === 'preview'
            ? 'split'
            : viewMode
        : readOnlyShowCode
          ? 'code'
          : 'preview';

    return (
        <NodeViewWrapper
            data-testid="doc-mermaid-block"
            data-view-mode={viewMode}
            className="my-3 overflow-hidden rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)]"
            contentEditable={false}
        >
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-1.5">
                <div className="flex items-center gap-1.5 text-xs font-semibold text-[var(--text-secondary)]">
                    <GitBranch className="h-3.5 w-3.5 text-[var(--accent-fg)]" />
                    <span>{t('docs.editor.mermaidBadge')}</span>
                </div>

                <div className="flex items-center gap-1">
                    {editor.isEditable ? (
                        <div className="inline-flex items-center rounded-md border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-0.5">
                            {(
                                [
                                    { mode: 'preview', label: t('docs.editor.mermaidViewPreview'), icon: Eye },
                                    { mode: 'split', label: t('docs.editor.mermaidViewSplit'), icon: Columns2 },
                                    { mode: 'code', label: t('docs.editor.mermaidViewCode'), icon: Code2 },
                                ] as const
                            ).map(({ mode, label, icon: Icon }) => (
                                <button
                                    key={mode}
                                    type="button"
                                    onClick={() => updateAttributes({ view_mode: mode })}
                                    className={`inline-flex cursor-pointer items-center gap-1 rounded px-2 py-0.5 text-[11px] font-medium transition-colors ${
                                        viewMode === mode
                                            ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                            : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                                    }`}
                                >
                                    <Icon className="h-3 w-3" />
                                    <span>{label}</span>
                                </button>
                            ))}
                        </div>
                    ) : (
                        <Button
                            type="button"
                            variant="ghost"
                            size="sm"
                            className="h-6 gap-1 px-2 text-[11px]"
                            onClick={() => setReadOnlyShowCode((v) => !v)}
                        >
                            {readOnlyShowCode ? <Eye className="h-3 w-3" /> : <Code2 className="h-3 w-3" />}
                            {readOnlyShowCode ? t('docs.editor.mermaidViewPreview') : t('docs.editor.mermaidViewCode')}
                        </Button>
                    )}

                    <Button
                        type="button"
                        variant="ghost"
                        size="sm"
                        className="h-6 gap-1 px-2 text-[11px]"
                        onClick={handleCopy}
                        aria-label={t('docs.editor.codeCopy')}
                    >
                        {copied ? <Check className="h-3 w-3 text-[var(--success-fg)]" /> : <Copy className="h-3 w-3" />}
                        <span className="hidden sm:inline">
                            {copied ? t('docs.editor.codeCopied') : t('docs.editor.codeCopy')}
                        </span>
                    </Button>

                    {editor.isEditable && (
                        <Button
                            type="button"
                            variant="ghost"
                            size="icon"
                            className="h-6 w-6 text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                            onClick={deleteNode}
                            aria-label={t('docs.editor.blockMenu.deleteBlock')}
                        >
                            <Trash2 className="h-3 w-3" />
                        </Button>
                    )}
                </div>
            </div>

            <div
                className={
                    effectiveMode === 'split'
                        ? 'grid grid-cols-1 divide-y divide-[var(--border-subtle)] lg:grid-cols-2 lg:divide-x lg:divide-y-0'
                        : ''
                }
            >
                {(effectiveMode === 'code' || effectiveMode === 'split') && (
                    <div className="bg-[var(--bg-canvas)] p-2.5">
                        {editor.isEditable ? (
                            <textarea
                                value={code}
                                rows={Math.max(4, Math.min(18, code.split('\n').length + 1))}
                                spellCheck={false}
                                placeholder={t('docs.editor.mermaidPlaceholder')}
                                onChange={(e) => updateAttributes({ code: e.target.value.slice(0, 32768) })}
                                className="w-full resize-y rounded border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-2 font-mono text-xs leading-relaxed text-[var(--text-primary)] outline-none focus:border-[var(--accent-primary)]"
                            />
                        ) : (
                            <pre className="m-0 overflow-x-auto bg-transparent p-1 font-mono text-xs leading-relaxed text-[var(--text-primary)]">
                                <code>{code}</code>
                            </pre>
                        )}
                    </div>
                )}

                {(effectiveMode === 'preview' || effectiveMode === 'split') && (
                    <div className="p-3">
                        <MermaidDiagramView code={code} />
                    </div>
                )}
            </div>
        </NodeViewWrapper>
    );
}

export const MermaidBlockNode = Node.create({
    name: 'mermaidBlock',
    group: 'block',
    atom: true,
    selectable: true,
    draggable: true,

    addAttributes() {
        return {
            code: {
                default: '',
                parseHTML: (element) =>
                    element.getAttribute('data-code') ??
                    element.querySelector('code')?.textContent ??
                    element.textContent ??
                    '',
                renderHTML: () => ({}),
            },
            view_mode: {
                default: 'preview',
                parseHTML: (element) => normalizeMermaidViewMode(element.getAttribute('data-view-mode')),
                renderHTML: (attributes) => ({ 'data-view-mode': normalizeMermaidViewMode(attributes.view_mode) }),
            },
        };
    },

    parseHTML() {
        return [{ tag: 'pre[data-mermaid-block]' }, { tag: 'pre.mermaid-block' }, { tag: 'pre[data-mermaid]' }];
    },

    renderHTML({ HTMLAttributes, node }) {
        return [
            'pre',
            mergeAttributes(
                { 'data-mermaid-block': 'true', 'data-mermaid': 'true', class: 'mermaid-block' },
                HTMLAttributes,
            ),
            ['code', {}, String(node.attrs.code ?? '')],
        ];
    },

    renderText({ node }) {
        return String(node.attrs.code ?? '');
    },

    addNodeView() {
        return ReactNodeViewRenderer(MermaidBlockView);
    },
});
