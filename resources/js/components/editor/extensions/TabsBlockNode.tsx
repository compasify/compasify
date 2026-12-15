import {
    mergeAttributes,
    Node,
    NodeViewContent,
    type NodeViewProps,
    NodeViewWrapper,
    ReactNodeViewRenderer,
} from '@tiptap/react';
import { ChevronLeft, ChevronRight, Pencil, Plus, Trash2 } from 'lucide-react';
import { createContext, useContext, useEffect, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { useTranslation } from '@/i18n';

const MAX_TABS = 12;

function sanitizeTabLanguage(raw: string): string | null {
    const trimmed = raw.trim();
    if (!trimmed || trimmed.length > 32) return null;
    return /^[A-Za-z0-9_.+-]+$/.test(trimmed) ? trimmed : null;
}

const TabsActiveContext = createContext<number>(0);

function TabPanelView({ getPos, editor }: NodeViewProps) {
    const activeTab = useContext(TabsActiveContext);

    let myIndex = 0;
    if (typeof getPos === 'function') {
        const pos = getPos();
        if (typeof pos === 'number' && pos >= 0 && pos <= editor.state.doc.content.size) {
            try {
                const $pos = editor.state.doc.resolve(pos);
                myIndex = $pos.index();
            } catch {
                myIndex = 0;
            }
        }
    }

    const isActive = myIndex === activeTab;

    return (
        <NodeViewWrapper
            data-testid="doc-tab-panel"
            data-tab-index={myIndex}
            className={isActive ? 'block p-3' : 'hidden'}
        >
            <NodeViewContent className="min-w-0 [&>*:first-child]:mt-0 [&>*:last-child]:mb-0" />
        </NodeViewWrapper>
    );
}

function TabsBlockView({ node, updateAttributes, editor, getPos, deleteNode }: NodeViewProps) {
    const { t } = useTranslation();
    const panels: { title: string; language: string | null }[] = [];
    node.forEach((child) => {
        panels.push({
            title: typeof child.attrs.title === 'string' && child.attrs.title.trim() ? child.attrs.title : 'Tab',
            language: typeof child.attrs.language === 'string' && child.attrs.language ? child.attrs.language : null,
        });
    });

    const clampIndex = (raw: number) => Math.max(0, Math.min(Math.max(0, panels.length - 1), raw));
    const attrActive = clampIndex(Number(node.attrs.active_tab ?? 0));
    const [localActive, setLocalActive] = useState(attrActive);
    const [editTabOpen, setEditTabOpen] = useState(false);

    useEffect(() => {
        setLocalActive(attrActive);
    }, [attrActive]);

    const activeIdx = editor.isEditable ? attrActive : clampIndex(localActive);

    const selectTab = (idx: number) => {
        const clamped = clampIndex(idx);
        setLocalActive(clamped);
        if (editor.isEditable) {
            updateAttributes({ active_tab: clamped });
        }
    };

    const mutatePanels = (
        transform: (
            children: (typeof node.content.content)[number][],
            active: number,
        ) => { nextChildren: (typeof node.content.content)[number][]; nextActive: number },
    ) => {
        if (!editor.isEditable || typeof getPos !== 'function') return;
        const pos = getPos();
        if (typeof pos !== 'number') return;
        const { state, view } = editor;
        const currentNode = state.doc.nodeAt(pos);
        if (!currentNode || currentNode.type.name !== 'tabsBlock') return;

        const existing: (typeof node.content.content)[number][] = [];
        currentNode.forEach((c) => existing.push(c));
        const { nextChildren, nextActive } = transform(existing, activeIdx);
        if (nextChildren.length === 0) return;

        const clampedActive = Math.max(0, Math.min(nextChildren.length - 1, nextActive));
        const updated = currentNode.type.create({ ...currentNode.attrs, active_tab: clampedActive }, nextChildren);
        view.dispatch(state.tr.replaceWith(pos, pos + currentNode.nodeSize, updated));
        setLocalActive(clampedActive);
    };

    const addTab = () => {
        if (panels.length >= MAX_TABS) return;
        mutatePanels((children) => {
            const { tabPanel, paragraph } = editor.state.schema.nodes;
            if (!tabPanel || !paragraph) return { nextChildren: children, nextActive: activeIdx };
            const newPanel = tabPanel.create({ title: `Tab ${children.length + 1}` }, paragraph.create());
            return {
                nextChildren: [...children, newPanel],
                nextActive: children.length,
            };
        });
    };

    const renameTab = (idx: number, title: string, language?: string | null) => {
        mutatePanels((children, curActive) => {
            const next = children.map((child, i) => {
                if (i !== idx) return child;
                const safeTitle = title.slice(0, 80);
                const safeLang = language !== undefined ? sanitizeTabLanguage(language ?? '') : child.attrs.language;
                return child.type.create(
                    { ...child.attrs, title: safeTitle || 'Tab', language: safeLang },
                    child.content,
                );
            });
            return { nextChildren: next, nextActive: curActive };
        });
    };

    const moveTab = (idx: number, delta: -1 | 1) => {
        const target = idx + delta;
        if (target < 0 || target >= panels.length) return;
        mutatePanels((children) => {
            const copy = [...children];
            const [moved] = copy.splice(idx, 1);
            copy.splice(target, 0, moved);
            return { nextChildren: copy, nextActive: target };
        });
    };

    const removeTab = (idx: number) => {
        if (panels.length <= 1) return;
        mutatePanels((children, curActive) => {
            const next = children.filter((_, i) => i !== idx);
            const nextActive = curActive >= next.length ? next.length - 1 : curActive > idx ? curActive - 1 : curActive;
            return { nextChildren: next, nextActive };
        });
        setEditTabOpen(false);
    };

    const activePanel = panels[activeIdx] ?? { title: 'Tab', language: null };

    return (
        <NodeViewWrapper
            data-testid="doc-tabs-block"
            data-active-tab={activeIdx}
            className="my-3 overflow-hidden rounded-lg border border-[var(--border-default)] bg-[var(--bg-canvas)]"
        >
            <div
                contentEditable={false}
                className="flex flex-wrap items-center justify-between gap-1 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 pt-1.5"
            >
                <div role="tablist" className="flex min-w-0 flex-1 flex-wrap items-center gap-1">
                    {panels.map((panel, idx) => {
                        const selected = idx === activeIdx;
                        return (
                            <button
                                key={idx}
                                type="button"
                                role="tab"
                                aria-selected={selected}
                                data-testid={`tab-trigger-${idx}`}
                                onClick={() => selectTab(idx)}
                                className={`inline-flex cursor-pointer items-center gap-1.5 rounded-t-md border-b-2 px-3 py-1.5 text-xs font-medium transition-colors ${
                                    selected
                                        ? 'border-[var(--accent-primary)] bg-[var(--bg-canvas)] text-[var(--accent-fg)]'
                                        : 'border-transparent text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]'
                                }`}
                            >
                                <span className="max-w-[10rem] truncate">{panel.title}</span>
                                {panel.language && (
                                    <span className="rounded bg-[var(--bg-subtle)] px-1 py-0.2 font-mono text-[10px] text-[var(--text-muted)]">
                                        {panel.language}
                                    </span>
                                )}
                            </button>
                        );
                    })}

                    {editor.isEditable && panels.length < MAX_TABS && (
                        <Button
                            type="button"
                            variant="ghost"
                            size="icon"
                            className="mb-1 h-6 w-6 text-[var(--text-muted)] hover:text-[var(--accent-fg)]"
                            onClick={addTab}
                            title={t('docs.editor.addTab')}
                            aria-label={t('docs.editor.addTab')}
                            data-testid="tabs-add-button"
                        >
                            <Plus className="h-3.5 w-3.5" />
                        </Button>
                    )}
                </div>

                {editor.isEditable && (
                    <div className="mb-1 flex items-center gap-0.5">
                        <Button
                            type="button"
                            variant="ghost"
                            size="icon"
                            className="h-6 w-6"
                            disabled={activeIdx <= 0}
                            onClick={() => moveTab(activeIdx, -1)}
                            aria-label={t('common.previous')}
                            data-testid="tab-move-left"
                        >
                            <ChevronLeft className="h-3.5 w-3.5" />
                        </Button>
                        <Button
                            type="button"
                            variant="ghost"
                            size="icon"
                            className="h-6 w-6"
                            disabled={activeIdx >= panels.length - 1}
                            onClick={() => moveTab(activeIdx, 1)}
                            aria-label={t('common.next')}
                            data-testid="tab-move-right"
                        >
                            <ChevronRight className="h-3.5 w-3.5" />
                        </Button>

                        <Popover open={editTabOpen} onOpenChange={setEditTabOpen}>
                            <PopoverTrigger asChild>
                                <Button
                                    type="button"
                                    variant="ghost"
                                    size="icon"
                                    className="h-6 w-6"
                                    title={t('docs.editor.renameTab')}
                                    aria-label={t('docs.editor.renameTab')}
                                    data-testid="tab-rename-trigger"
                                >
                                    <Pencil className="h-3 w-3" />
                                </Button>
                            </PopoverTrigger>
                            <PopoverContent align="end" className="w-64 space-y-2.5 p-3">
                                <div className="space-y-1">
                                    <label className="text-[11px] font-semibold text-[var(--text-secondary)]">
                                        {t('docs.editor.renameTab')}
                                    </label>
                                    <Input
                                        autoFocus
                                        value={activePanel.title}
                                        maxLength={80}
                                        placeholder={t('docs.editor.tabTitlePlaceholder')}
                                        onChange={(e) => renameTab(activeIdx, e.target.value)}
                                        onKeyDown={(e) => {
                                            if (e.key === 'Enter' || e.key === 'Escape') {
                                                e.preventDefault();
                                                setEditTabOpen(false);
                                            }
                                        }}
                                        className="h-7 text-xs"
                                    />
                                </div>
                                <div className="space-y-1">
                                    <label className="text-[11px] font-semibold text-[var(--text-secondary)]">
                                        {t('docs.editor.codeLanguage')} ({t('common.optional')})
                                    </label>
                                    <Input
                                        value={activePanel.language ?? ''}
                                        maxLength={32}
                                        placeholder={t('docs.editor.tabLanguagePlaceholder')}
                                        onChange={(e) => renameTab(activeIdx, activePanel.title, e.target.value)}
                                        className="h-7 font-mono text-xs"
                                    />
                                </div>
                                {panels.length > 1 && (
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        size="sm"
                                        className="h-7 w-full justify-start gap-1.5 text-xs text-[var(--danger-fg)] hover:bg-[var(--danger-bg)]"
                                        onClick={() => removeTab(activeIdx)}
                                        data-testid="tab-delete-button"
                                    >
                                        <Trash2 className="h-3.5 w-3.5" />
                                        {t('docs.editor.deleteTab')}
                                    </Button>
                                )}
                            </PopoverContent>
                        </Popover>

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
                    </div>
                )}
            </div>

            <TabsActiveContext.Provider value={activeIdx}>
                <NodeViewContent />
            </TabsActiveContext.Provider>
        </NodeViewWrapper>
    );
}

export const TabPanelNode = Node.create({
    name: 'tabPanel',
    content: 'block+',
    isolating: true,
    defining: true,

    addAttributes() {
        return {
            title: {
                default: 'Tab',
                parseHTML: (element) => element.getAttribute('data-title')?.trim() || 'Tab',
                renderHTML: (attributes) => ({ 'data-title': String(attributes.title || 'Tab').slice(0, 80) }),
            },
            language: {
                default: null,
                parseHTML: (element) => sanitizeTabLanguage(element.getAttribute('data-language') ?? ''),
                renderHTML: (attributes) => {
                    const lang = sanitizeTabLanguage(String(attributes.language ?? ''));
                    return lang ? { 'data-language': lang } : {};
                },
            },
        };
    },

    parseHTML() {
        return [{ tag: 'div.tab-panel' }, { tag: 'div[data-tab-panel]' }];
    },

    renderHTML({ HTMLAttributes }) {
        return ['div', mergeAttributes({ 'data-tab-panel': 'true', class: 'tab-panel' }, HTMLAttributes), 0];
    },

    addNodeView() {
        return ReactNodeViewRenderer(TabPanelView);
    },
});

export const TabsBlockNode = Node.create({
    name: 'tabsBlock',
    group: 'block',
    content: 'tabPanel+',
    defining: true,
    isolating: true,
    draggable: true,

    addAttributes() {
        return {
            active_tab: {
                default: 0,
                parseHTML: (element) => Math.max(0, Number(element.getAttribute('data-active-tab')) || 0),
                renderHTML: (attributes) => ({ 'data-active-tab': Math.max(0, Number(attributes.active_tab ?? 0)) }),
            },
        };
    },

    parseHTML() {
        return [{ tag: 'div.tabs-block' }, { tag: 'div[data-tabs-block]' }];
    },

    renderHTML({ HTMLAttributes }) {
        return ['div', mergeAttributes({ 'data-tabs-block': 'true', class: 'tabs-block' }, HTMLAttributes), 0];
    },

    addNodeView() {
        return ReactNodeViewRenderer(TabsBlockView);
    },
});
