import CodeBlockLowlight from '@tiptap/extension-code-block-lowlight';
import { NodeViewContent, type NodeViewProps, NodeViewWrapper, ReactNodeViewRenderer } from '@tiptap/react';
import { Check, Code2, Copy, Eye, FileCode2, ListOrdered, WrapText } from 'lucide-react';
import { useMemo, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { MermaidDiagramView } from './MermaidBlockNode';

const PLAIN_LANGUAGE = 'plaintext';

export function CodeBlockEnhancedCard({
    code,
    language,
    filename,
    showLineNumbers = false,
    wordWrap = false,
}: {
    code: string;
    language?: string | null;
    filename?: string | null;
    showLineNumbers?: boolean;
    wordWrap?: boolean;
}) {
    const { t } = useTranslation();
    const [copied, setCopied] = useState(false);
    const [lineNumbers, setLineNumbers] = useState(showLineNumbers);
    const [wrap, setWrap] = useState(wordWrap);
    const [showMermaidCode, setShowMermaidCode] = useState(false);

    const isMermaid = (language ?? '').toLowerCase() === 'mermaid';
    const lineCount = Math.max(1, code.split('\n').length);

    const handleCopy = () => {
        void navigator.clipboard?.writeText(code).then(() => {
            setCopied(true);
            window.setTimeout(() => setCopied(false), 1500);
        });
    };

    return (
        <div
            data-testid="doc-code-block"
            data-filename={filename || undefined}
            data-line-numbers={lineNumbers ? 'true' : 'false'}
            data-word-wrap={wrap ? 'true' : 'false'}
            className="my-3 overflow-hidden rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)]"
        >
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-1.5">
                <div className="flex min-w-0 items-center gap-2 text-xs">
                    <FileCode2 className="h-3.5 w-3.5 shrink-0 text-[var(--accent-fg)]" />
                    {filename ? (
                        <span className="truncate font-mono text-xs font-medium text-[var(--text-primary)]">
                            {filename}
                        </span>
                    ) : null}
                    <span className="rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 font-mono text-[11px] text-[var(--text-secondary)]">
                        {language || t('docs.editor.plainText')}
                    </span>
                </div>

                <div className="flex items-center gap-1">
                    {isMermaid && (
                        <Button
                            type="button"
                            variant="ghost"
                            size="sm"
                            className="h-6 gap-1 px-2 text-[11px]"
                            onClick={() => setShowMermaidCode((v) => !v)}
                        >
                            {showMermaidCode ? <Eye className="h-3 w-3" /> : <Code2 className="h-3 w-3" />}
                            {showMermaidCode ? t('docs.editor.mermaidViewPreview') : t('docs.editor.mermaidViewCode')}
                        </Button>
                    )}
                    <Button
                        type="button"
                        variant={lineNumbers ? 'secondary' : 'ghost'}
                        size="icon"
                        className="h-6 w-6"
                        onClick={() => setLineNumbers((v) => !v)}
                        title={t('docs.editor.codeLineNumbers')}
                        aria-label={t('docs.editor.codeLineNumbers')}
                        aria-pressed={lineNumbers}
                    >
                        <ListOrdered className="h-3.5 w-3.5" />
                    </Button>
                    <Button
                        type="button"
                        variant={wrap ? 'secondary' : 'ghost'}
                        size="icon"
                        className="h-6 w-6"
                        onClick={() => setWrap((v) => !v)}
                        title={t('docs.editor.codeWordWrap')}
                        aria-label={t('docs.editor.codeWordWrap')}
                        aria-pressed={wrap}
                    >
                        <WrapText className="h-3.5 w-3.5" />
                    </Button>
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
                </div>
            </div>

            {isMermaid && !showMermaidCode ? (
                <div className="p-3">
                    <MermaidDiagramView code={code} />
                </div>
            ) : (
                <div className="flex overflow-x-auto bg-[var(--bg-subtle)]/40 font-mono text-xs leading-[1.6]">
                    {lineNumbers && (
                        <div
                            aria-hidden="true"
                            className="select-none border-r border-[var(--border-subtle)] bg-[var(--bg-subtle)]/60 px-2.5 py-3 text-right font-mono text-[11px] leading-[1.6] text-[var(--text-muted)]"
                        >
                            {Array.from({ length: lineCount }, (_, idx) => (
                                <div key={idx}>{idx + 1}</div>
                            ))}
                        </div>
                    )}
                    <pre className="m-0 min-w-0 flex-1 bg-transparent p-3 font-mono text-xs leading-[1.6]">
                        <code className={wrap ? 'whitespace-pre-wrap break-words' : 'whitespace-pre'}>{code}</code>
                    </pre>
                </div>
            )}
        </div>
    );
}

function CodeBlockEnhancedView({ node, updateAttributes, editor, extension }: NodeViewProps) {
    const { t } = useTranslation();
    const [copied, setCopied] = useState(false);
    const [mermaidView, setMermaidView] = useState<'preview' | 'code' | 'split'>('split');

    const rawLang = typeof node.attrs.language === 'string' && node.attrs.language ? node.attrs.language : '';
    const selectLang = rawLang || PLAIN_LANGUAGE;
    const filename = typeof node.attrs.filename === 'string' ? node.attrs.filename : '';
    const showLineNumbers = Boolean(node.attrs.show_line_numbers);
    const wordWrap = Boolean(node.attrs.word_wrap);
    const isMermaid = rawLang.toLowerCase() === 'mermaid';
    const text = node.textContent ?? '';
    const lineCount = Math.max(1, text.split('\n').length);

    const languages = useMemo(() => {
        const lowlightInst = (extension.options as { lowlight?: { listLanguages?: () => string[] } }).lowlight;
        const list = typeof lowlightInst?.listLanguages === 'function' ? lowlightInst.listLanguages() : [];
        const merged = new Set<string>([PLAIN_LANGUAGE, ...list.sort()]);
        if (rawLang) merged.add(rawLang);
        return Array.from(merged);
    }, [extension.options, rawLang]);

    const handleCopy = () => {
        void navigator.clipboard?.writeText(text).then(() => {
            setCopied(true);
            window.setTimeout(() => setCopied(false), 1500);
        });
    };

    if (!editor.isEditable) {
        return (
            <NodeViewWrapper contentEditable={false}>
                <CodeBlockEnhancedCard
                    code={text}
                    language={rawLang || null}
                    filename={filename || null}
                    showLineNumbers={showLineNumbers}
                    wordWrap={wordWrap}
                />
            </NodeViewWrapper>
        );
    }

    return (
        <NodeViewWrapper
            data-testid="doc-code-block"
            data-filename={filename || undefined}
            data-line-numbers={showLineNumbers ? 'true' : 'false'}
            data-word-wrap={wordWrap ? 'true' : 'false'}
            className="my-3 overflow-hidden rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)]"
        >
            <div
                contentEditable={false}
                className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-1.5"
            >
                <div className="flex min-w-0 flex-1 items-center gap-2">
                    <FileCode2 className="h-3.5 w-3.5 shrink-0 text-[var(--accent-fg)]" />
                    <input
                        type="text"
                        value={filename}
                        maxLength={160}
                        aria-label={t('docs.editor.codeFilename')}
                        placeholder={t('docs.editor.codeFilenamePlaceholder')}
                        onChange={(e) =>
                            updateAttributes({ filename: e.target.value ? e.target.value.slice(0, 160) : null })
                        }
                        className="min-w-[8rem] max-w-[16rem] rounded border border-transparent bg-transparent px-1.5 py-0.5 font-mono text-xs text-[var(--text-primary)] outline-none placeholder:text-[var(--text-muted)] hover:border-[var(--border-subtle)] focus:border-[var(--accent-primary)] focus:bg-[var(--bg-canvas)]"
                    />
                </div>

                <div className="flex flex-wrap items-center gap-1">
                    <Select
                        value={selectLang}
                        onValueChange={(lang) => updateAttributes({ language: lang === PLAIN_LANGUAGE ? null : lang })}
                    >
                        <SelectTrigger
                            className="h-6 w-32 px-2 text-[11px]"
                            aria-label={t('docs.editor.codeLanguage')}
                            data-testid="code-block-language-select"
                        >
                            <SelectValue />
                        </SelectTrigger>
                        <SelectContent className="max-h-72">
                            {languages.map((lang) => (
                                <SelectItem key={lang} value={lang} className="text-xs">
                                    {lang === PLAIN_LANGUAGE ? t('docs.editor.plainText') : lang}
                                </SelectItem>
                            ))}
                        </SelectContent>
                    </Select>

                    {isMermaid && (
                        <div className="inline-flex items-center rounded border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-0.5">
                            {(['preview', 'split', 'code'] as const).map((m) => (
                                <button
                                    key={m}
                                    type="button"
                                    onClick={() => setMermaidView(m)}
                                    className={`cursor-pointer rounded px-1.5 py-0.5 text-[10px] font-medium ${
                                        mermaidView === m
                                            ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                            : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                                    }`}
                                >
                                    {m === 'preview'
                                        ? t('docs.editor.mermaidViewPreview')
                                        : m === 'split'
                                          ? t('docs.editor.mermaidViewSplit')
                                          : t('docs.editor.mermaidViewCode')}
                                </button>
                            ))}
                        </div>
                    )}

                    <Button
                        type="button"
                        variant={showLineNumbers ? 'secondary' : 'ghost'}
                        size="icon"
                        className="h-6 w-6"
                        onClick={() => updateAttributes({ show_line_numbers: !showLineNumbers })}
                        title={t('docs.editor.codeLineNumbers')}
                        aria-label={t('docs.editor.codeLineNumbers')}
                        aria-pressed={showLineNumbers}
                        data-testid="code-line-numbers-toggle"
                    >
                        <ListOrdered className="h-3.5 w-3.5" />
                    </Button>

                    <Button
                        type="button"
                        variant={wordWrap ? 'secondary' : 'ghost'}
                        size="icon"
                        className="h-6 w-6"
                        onClick={() => updateAttributes({ word_wrap: !wordWrap })}
                        title={t('docs.editor.codeWordWrap')}
                        aria-label={t('docs.editor.codeWordWrap')}
                        aria-pressed={wordWrap}
                        data-testid="code-word-wrap-toggle"
                    >
                        <WrapText className="h-3.5 w-3.5" />
                    </Button>

                    <Button
                        type="button"
                        variant="ghost"
                        size="sm"
                        className="h-6 gap-1 px-2 text-[11px]"
                        onClick={handleCopy}
                        aria-label={t('docs.editor.codeCopy')}
                        data-testid="code-copy-button"
                    >
                        {copied ? <Check className="h-3 w-3 text-[var(--success-fg)]" /> : <Copy className="h-3 w-3" />}
                        <span className="hidden sm:inline">
                            {copied ? t('docs.editor.codeCopied') : t('docs.editor.codeCopy')}
                        </span>
                    </Button>
                </div>
            </div>

            <div
                className={
                    isMermaid && mermaidView === 'split'
                        ? 'grid grid-cols-1 divide-y divide-[var(--border-subtle)] lg:grid-cols-2 lg:divide-x lg:divide-y-0'
                        : ''
                }
            >
                {(!isMermaid || mermaidView !== 'preview') && (
                    <div className="flex overflow-x-auto bg-[var(--bg-subtle)]/40 font-mono text-xs leading-[1.6]">
                        {showLineNumbers && (
                            <div
                                contentEditable={false}
                                aria-hidden="true"
                                className="select-none border-r border-[var(--border-subtle)] bg-[var(--bg-subtle)]/60 px-2.5 py-3 text-right font-mono text-[11px] leading-[1.6] text-[var(--text-muted)]"
                            >
                                {Array.from({ length: lineCount }, (_, idx) => (
                                    <div key={idx}>{idx + 1}</div>
                                ))}
                            </div>
                        )}
                        <pre className="m-0 min-w-0 flex-1 bg-transparent p-3 font-mono text-xs leading-[1.6]">
                            <NodeViewContent<'code'>
                                as="code"
                                className={`block outline-none ${
                                    wordWrap ? 'whitespace-pre-wrap break-words' : 'whitespace-pre'
                                }`}
                            />
                        </pre>
                    </div>
                )}

                {isMermaid && mermaidView !== 'code' && (
                    <div contentEditable={false} className="bg-[var(--bg-surface)] p-3">
                        <MermaidDiagramView code={text} />
                    </div>
                )}
            </div>
        </NodeViewWrapper>
    );
}

export const CodeBlockEnhancedNode = CodeBlockLowlight.extend({
    addAttributes() {
        return {
            ...this.parent?.(),
            filename: {
                default: null,
                parseHTML: (element) => element.getAttribute('data-filename') || null,
                renderHTML: (attributes) =>
                    attributes.filename ? { 'data-filename': String(attributes.filename).slice(0, 160) } : {},
            },
            show_line_numbers: {
                default: false,
                parseHTML: (element) => element.getAttribute('data-line-numbers') === 'true',
                renderHTML: (attributes) => (attributes.show_line_numbers ? { 'data-line-numbers': 'true' } : {}),
            },
            word_wrap: {
                default: false,
                parseHTML: (element) => element.getAttribute('data-word-wrap') === 'true',
                renderHTML: (attributes) => (attributes.word_wrap ? { 'data-word-wrap': 'true' } : {}),
            },
        };
    },

    addNodeView() {
        return ReactNodeViewRenderer(CodeBlockEnhancedView);
    },
});
