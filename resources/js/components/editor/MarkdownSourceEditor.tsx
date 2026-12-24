import { Check, Copy } from 'lucide-react';
import { useCallback, useMemo, useRef, useState } from 'react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';
import type { PageTreeItem } from '@/types/docs';
import { DocPageIcon } from '@/components/icons/DocsIcons';

export interface MarkdownSourceEditorProps {
    value: string;
    onChange: (next: string) => void;
    editable: boolean;
    pages?: PageTreeItem[];
    currentPageId?: number | null;
    className?: string;
}

export function MarkdownSourceEditor({
    value,
    onChange,
    editable,
    pages = [],
    currentPageId = null,
    className = '',
}: MarkdownSourceEditorProps) {
    const { t } = useTranslation();
    const textareaRef = useRef<HTMLTextAreaElement>(null);
    const gutterRef = useRef<HTMLDivElement>(null);
    const [copied, setCopied] = useState(false);
    const [wikiMatch, setWikiMatch] = useState<{ start: number; end: number; query: string } | null>(null);
    const [selectedIdx, setSelectedIdx] = useState(0);

    const lines = useMemo(() => value.split(/\r?\n/), [value]);

    const filteredPages = useMemo(() => {
        if (!wikiMatch) return [];
        const q = wikiMatch.query.trim().toLowerCase();
        return pages
            .filter((p) => p.id !== currentPageId && !p.archived_at)
            .filter((p) => !q || p.title.toLowerCase().includes(q))
            .slice(0, 8);
    }, [wikiMatch, pages, currentPageId]);

    const syncScroll = () => {
        if (textareaRef.current && gutterRef.current) {
            gutterRef.current.scrollTop = textareaRef.current.scrollTop;
        }
    };

    const detectWikiTrigger = useCallback((text: string, caret: number) => {
        const before = text.slice(0, caret);
        const lineStart = before.lastIndexOf('\n') + 1;
        const lineBefore = before.slice(lineStart);
        const openIdx = lineBefore.lastIndexOf('[[');
        if (openIdx === -1) {
            setWikiMatch(null);
            return;
        }
        const query = lineBefore.slice(openIdx + 2);
        if (query.includes(']]') || /^toc$/i.test(query.trim())) {
            setWikiMatch(null);
            return;
        }
        setWikiMatch({ start: lineStart + openIdx, end: caret, query });
        setSelectedIdx(0);
    }, []);

    const insertWikiPage = (page: PageTreeItem) => {
        if (!wikiMatch) return;
        const token = `[[page:${page.id}|${page.title || t('docs.untitled')}]]`;
        const next = `${value.slice(0, wikiMatch.start)}${token}${value.slice(wikiMatch.end)}`;
        onChange(next);
        setWikiMatch(null);
        const nextCaret = wikiMatch.start + token.length;
        requestAnimationFrame(() => {
            if (textareaRef.current) {
                textareaRef.current.focus();
                textareaRef.current.setSelectionRange(nextCaret, nextCaret);
            }
        });
    };

    const handleCopy = async () => {
        try {
            await navigator.clipboard.writeText(value);
            setCopied(true);
            toast.success(t('docs.editor.copiedAsMarkdown'));
            setTimeout(() => setCopied(false), 1600);
        } catch {
            toast.error(t('docs.editor.copyFailed'));
        }
    };

    return (
        <div
            data-testid="markdown-source-editor"
            className={`relative flex flex-col overflow-hidden rounded-lg border border-[var(--border-default)] bg-[var(--bg-canvas)] ${className}`}
        >
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-1.5 text-[11px] text-[var(--text-muted)]">
                <span className="truncate font-mono">{t('docs.editor.sourceHint')}</span>
                <div className="flex items-center gap-2">
                    <span className="font-mono">{t('docs.editor.lineCount', { count: lines.length })}</span>
                    <Button
                        type="button"
                        variant="ghost"
                        size="sm"
                        onClick={handleCopy}
                        data-testid="source-copy-btn"
                        className="h-6 gap-1 px-2 text-[11px]"
                    >
                        {copied ? <Check className="h-3 w-3 text-[#1F845A]" /> : <Copy className="h-3 w-3" />}
                        <span>{t('docs.editor.copySource')}</span>
                    </Button>
                </div>
            </div>

            <div className="relative flex min-h-[55vh] flex-1">
                <div
                    ref={gutterRef}
                    aria-hidden="true"
                    className="w-11 shrink-0 select-none overflow-hidden border-r border-[var(--border-subtle)] bg-[var(--bg-surface)] py-3 pr-2 text-right font-mono text-xs leading-6 text-[var(--text-muted)]"
                >
                    {lines.map((_, idx) => (
                        <div key={idx}>{idx + 1}</div>
                    ))}
                </div>

                <textarea
                    ref={textareaRef}
                    value={value}
                    readOnly={!editable}
                    spellCheck={false}
                    data-testid="markdown-source-textarea"
                    placeholder={t('docs.editor.sourcePlaceholder')}
                    onScroll={syncScroll}
                    onChange={(e) => {
                        onChange(e.target.value);
                        detectWikiTrigger(e.target.value, e.target.selectionStart ?? e.target.value.length);
                    }}
                    onKeyUp={(e) => {
                        if (['ArrowUp', 'ArrowDown', 'Enter', 'Escape'].includes(e.key)) return;
                        detectWikiTrigger(e.currentTarget.value, e.currentTarget.selectionStart ?? 0);
                    }}
                    onKeyDown={(e) => {
                        if (wikiMatch && filteredPages.length > 0) {
                            if (e.key === 'ArrowDown') {
                                e.preventDefault();
                                setSelectedIdx((prev) => (prev + 1) % filteredPages.length);
                                return;
                            }
                            if (e.key === 'ArrowUp') {
                                e.preventDefault();
                                setSelectedIdx((prev) => (prev + filteredPages.length - 1) % filteredPages.length);
                                return;
                            }
                            if (e.key === 'Enter' || e.key === 'Tab') {
                                e.preventDefault();
                                insertWikiPage(filteredPages[selectedIdx] ?? filteredPages[0]);
                                return;
                            }
                            if (e.key === 'Escape') {
                                setWikiMatch(null);
                                return;
                            }
                        }
                        if (e.key === 'Tab' && editable) {
                            e.preventDefault();
                            const el = e.currentTarget;
                            const start = el.selectionStart ?? 0;
                            const end = el.selectionEnd ?? 0;
                            const next = `${value.slice(0, start)}  ${value.slice(end)}`;
                            onChange(next);
                            requestAnimationFrame(() => {
                                el.setSelectionRange(start + 2, start + 2);
                            });
                        }
                    }}
                    className="min-h-[55vh] w-full flex-1 resize-none bg-transparent px-4 py-3 font-mono text-[13px] leading-6 text-[var(--text-primary)] outline-none placeholder:text-[var(--text-muted)]"
                />

                {wikiMatch && editable && (
                    <div
                        data-testid="source-wiki-autocomplete"
                        className="absolute bottom-3 left-14 z-30 max-h-56 w-72 overflow-y-auto rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-1 shadow-lg"
                    >
                        {filteredPages.length === 0 ? (
                            <div className="px-2.5 py-2 text-xs text-[var(--text-muted)]">
                                {t('docs.editor.wikiLinkEmpty')}
                            </div>
                        ) : (
                            filteredPages.map((pg, idx) => (
                                <button
                                    key={pg.id}
                                    type="button"
                                    onClick={() => insertWikiPage(pg)}
                                    className={`flex w-full cursor-pointer items-center gap-2 rounded-md px-2 py-1.5 text-left text-xs ${
                                        idx === selectedIdx
                                            ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                            : 'text-[var(--text-primary)] hover:bg-[var(--bg-hover)]'
                                    }`}
                                >
                                    {pg.icon_emoji ? (
                                        <span className="w-4 text-center">{pg.icon_emoji}</span>
                                    ) : (
                                        <DocPageIcon className="h-3.5 w-3.5 shrink-0" />
                                    )}
                                    <span className="truncate font-medium">{pg.title || t('docs.untitled')}</span>
                                </button>
                            ))
                        )}
                    </div>
                )}
            </div>
        </div>
    );
}

export default MarkdownSourceEditor;
