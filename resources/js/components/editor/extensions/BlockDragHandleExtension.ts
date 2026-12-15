import type { Node as PmNode } from '@tiptap/pm/model';
import { NodeSelection, Plugin, PluginKey, Selection, TextSelection } from '@tiptap/pm/state';
import { Decoration, DecorationSet, type EditorView } from '@tiptap/pm/view';
import { type Editor, Extension } from '@tiptap/react';
import { toast } from 'sonner';
import type { TranslationKey } from '@/i18n';
import { CALLOUT_DEFAULT_ICONS } from './CalloutNode';

const blockDragHandleKey = new PluginKey('docBlockDragHandle');

export type BlockCommentHandler = (selection: { from: number; to: number; text: string }) => void;

export interface BlockDragHandleOptions {
    getTranslate: () => (key: TranslationKey) => string;
    canComment: () => boolean;
    onAddComment?: BlockCommentHandler;
}

interface TopLevelBlockInfo {
    node: PmNode;
    pos: number;
    end: number;
    index: number;
    dom: HTMLElement;
}

function findTopLevelBlockAtPos(doc: PmNode, pos: number): { index: number; pos: number; node: PmNode } | null {
    if (doc.childCount === 0) return null;
    const clamped = Math.max(0, Math.min(pos, doc.content.size));
    const $pos = doc.resolve(clamped);
    if ($pos.depth === 0) {
        const idx = Math.min($pos.index(0), doc.childCount - 1);
        let offset = 0;
        for (let i = 0; i < idx; i++) offset += doc.child(i).nodeSize;
        return { index: idx, pos: offset, node: doc.child(idx) };
    }
    const index = $pos.index(0);
    return { index, pos: $pos.before(1), node: doc.child(index) };
}

function moveTopLevelBlock(editor: Editor, direction: -1 | 1): boolean {
    const { state, view } = editor;
    const { doc, selection } = state;
    const current = findTopLevelBlockAtPos(doc, selection.from);
    if (!current) return false;

    const targetIndex = current.index + direction;
    if (targetIndex < 0 || targetIndex >= doc.childCount) return false;

    const nodes: PmNode[] = [];
    for (let i = 0; i < doc.childCount; i++) {
        nodes.push(doc.child(i));
    }
    const [moved] = nodes.splice(current.index, 1);
    nodes.splice(targetIndex, 0, moved);

    let newBlockPos = 0;
    for (let i = 0; i < targetIndex; i++) {
        newBlockPos += nodes[i].nodeSize;
    }

    const tr = state.tr.replaceWith(0, doc.content.size, nodes);
    const insidePos = Math.min(newBlockPos + 1, tr.doc.content.size);
    const nextSel = moved.isAtom
        ? NodeSelection.create(tr.doc, newBlockPos)
        : Selection.near(tr.doc.resolve(insidePos));
    tr.setSelection(nextSel);
    tr.scrollIntoView();
    view.dispatch(tr);
    return true;
}

function findBlockByClientY(view: EditorView, clientY: number): TopLevelBlockInfo | null {
    const { doc } = view.state;
    let offset = 0;
    let fallback: TopLevelBlockInfo | null = null;
    let bestDist = Infinity;

    for (let i = 0; i < doc.childCount; i++) {
        const node = doc.child(i);
        const dom = view.nodeDOM(offset);
        if (dom instanceof HTMLElement) {
            const rect = dom.getBoundingClientRect();
            if (clientY >= rect.top - 4 && clientY <= rect.bottom + 4) {
                return { node, pos: offset, end: offset + node.nodeSize, index: i, dom };
            }
            const dist = Math.min(Math.abs(clientY - rect.top), Math.abs(clientY - rect.bottom));
            if (dist < bestDist && dist < 48) {
                bestDist = dist;
                fallback = { node, pos: offset, end: offset + node.nodeSize, index: i, dom };
            }
        }
        offset += node.nodeSize;
    }
    return fallback;
}

function createTurnIntoNode(editor: Editor, block: TopLevelBlockInfo, kind: string): PmNode | null {
    const { schema } = editor.state;
    const text = block.node.textContent;
    const inline = text ? [schema.text(text)] : [];
    const p = (schema.nodes.paragraph ?? null)?.create(null, inline);

    switch (kind) {
        case 'paragraph':
            return p ?? null;
        case 'heading1':
            return schema.nodes.heading?.create({ level: 1 }, inline) ?? null;
        case 'heading2':
            return schema.nodes.heading?.create({ level: 2 }, inline) ?? null;
        case 'heading3':
            return schema.nodes.heading?.create({ level: 3 }, inline) ?? null;
        case 'bulletList':
            return p && schema.nodes.listItem && schema.nodes.bulletList
                ? schema.nodes.bulletList.create(null, schema.nodes.listItem.create(null, p))
                : null;
        case 'orderedList':
            return p && schema.nodes.listItem && schema.nodes.orderedList
                ? schema.nodes.orderedList.create(null, schema.nodes.listItem.create(null, p))
                : null;
        case 'taskList':
            return p && schema.nodes.taskItem && schema.nodes.taskList
                ? schema.nodes.taskList.create(null, schema.nodes.taskItem.create({ checked: false }, p))
                : null;
        case 'blockquote':
            return p && schema.nodes.blockquote ? schema.nodes.blockquote.create(null, p) : null;
        case 'callout':
            return p && schema.nodes.callout
                ? schema.nodes.callout.create({ tone: 'info', icon: CALLOUT_DEFAULT_ICONS.info }, p)
                : null;
        case 'toggleBlock':
            return p && schema.nodes.toggleBlock
                ? schema.nodes.toggleBlock.create({ title: text, open: true }, schema.nodes.paragraph.create())
                : null;
        case 'codeBlock':
            return schema.nodes.codeBlock?.create({ language: null }, text ? schema.text(text) : null) ?? null;
        default:
            return null;
    }
}

export const BlockDragHandleExtension = Extension.create<BlockDragHandleOptions>({
    name: 'docBlockDragHandle',

    addOptions() {
        return {
            getTranslate: () => (key) => key,
            canComment: () => false,
            onAddComment: undefined,
        };
    },

    addKeyboardShortcuts() {
        return {
            'Alt-Shift-ArrowUp': () => {
                if (!this.editor.isEditable) return false;
                return moveTopLevelBlock(this.editor, -1);
            },
            'Alt-Shift-ArrowDown': () => {
                if (!this.editor.isEditable) return false;
                return moveTopLevelBlock(this.editor, 1);
            },
        };
    },

    addProseMirrorPlugins() {
        const editor = this.editor;
        const options = this.options;

        return [
            new Plugin({
                key: blockDragHandleKey,
                props: {
                    decorations(state) {
                        const active = findTopLevelBlockAtPos(state.doc, state.selection.from);
                        if (!active) return DecorationSet.empty;
                        return DecorationSet.create(state.doc, [
                            Decoration.node(active.pos, active.pos + active.node.nodeSize, {
                                class: 'doc-active-block',
                                'data-block-index': String(active.index + 1),
                            }),
                        ]);
                    },
                },
                view(editorView) {
                    if (typeof document === 'undefined') return {};

                    let activeBlock: TopLevelBlockInfo | null = null;
                    let menuOpen = false;
                    let hideTimer: number | null = null;

                    const gutter = document.createElement('div');
                    gutter.className = 'doc-block-gutter hidden print:hidden';
                    gutter.setAttribute('data-testid', 'doc-block-gutter');

                    const addBtn = document.createElement('button');
                    addBtn.type = 'button';
                    addBtn.className = 'doc-block-gutter-btn';
                    addBtn.setAttribute('data-testid', 'block-add-btn');
                    addBtn.textContent = '+';

                    const dragBtn = document.createElement('button');
                    dragBtn.type = 'button';
                    dragBtn.draggable = true;
                    dragBtn.className = 'doc-block-gutter-btn cursor-grab active:cursor-grabbing';
                    dragBtn.setAttribute('data-testid', 'block-drag-handle');
                    dragBtn.textContent = '⋮⋮';

                    const menu = document.createElement('div');
                    menu.className =
                        'doc-block-menu hidden fixed z-50 w-52 rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-1 text-xs text-[var(--text-primary)] shadow-lg';
                    menu.setAttribute('data-testid', 'block-action-menu');

                    gutter.append(addBtn, dragBtn);
                    document.body.append(gutter, menu);

                    const closeMenu = () => {
                        menuOpen = false;
                        menu.classList.add('hidden');
                        menu.innerHTML = '';
                    };

                    const hideGutter = () => {
                        if (menuOpen) return;
                        gutter.classList.add('hidden');
                        activeBlock = null;
                    };

                    const positionGutter = (block: TopLevelBlockInfo) => {
                        if (!editor.isEditable) {
                            hideGutter();
                            return;
                        }
                        activeBlock = block;
                        const rect = block.dom.getBoundingClientRect();
                        const editorRect = editorView.dom.getBoundingClientRect();
                        const left = Math.max(8, editorRect.left - 52);
                        const top = rect.top + Math.min(4, Math.max(0, rect.height / 2 - 12));

                        const t = options.getTranslate();
                        addBtn.title = t('docs.editor.blockMenu.addBlockBelow');
                        addBtn.setAttribute('aria-label', addBtn.title);
                        dragBtn.title = t('docs.editor.blockMenu.dragToReorder');
                        dragBtn.setAttribute('aria-label', dragBtn.title);

                        gutter.style.position = 'fixed';
                        gutter.style.left = `${left}px`;
                        gutter.style.top = `${top}px`;
                        gutter.style.zIndex = '30';
                        gutter.classList.remove('hidden');
                    };

                    const buildMenu = (block: TopLevelBlockInfo) => {
                        const t = options.getTranslate();
                        menu.innerHTML = '';

                        const addHeader = (text: string) => {
                            const h = document.createElement('div');
                            h.className =
                                'px-2 py-1 text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]';
                            h.textContent = text;
                            menu.appendChild(h);
                        };

                        const addItem = (label: string, onSelect: () => void, danger = false, testId?: string) => {
                            const btn = document.createElement('button');
                            btn.type = 'button';
                            if (testId) btn.setAttribute('data-testid', testId);
                            btn.className = `flex w-full cursor-pointer items-center rounded px-2 py-1.5 text-left transition-colors ${
                                danger
                                    ? 'text-[var(--danger-fg)] hover:bg-[var(--danger-bg)]'
                                    : 'hover:bg-[var(--bg-hover)]'
                            }`;
                            btn.textContent = label;
                            btn.addEventListener('click', (e) => {
                                e.stopPropagation();
                                closeMenu();
                                onSelect();
                            });
                            menu.appendChild(btn);
                        };

                        const addSep = () => {
                            const sep = document.createElement('div');
                            sep.className = 'my-1 h-px bg-[var(--border-subtle)]';
                            menu.appendChild(sep);
                        };

                        addHeader(t('docs.editor.blockMenu.turnInto'));
                        const turnTargets: Array<[string, TranslationKey]> = [
                            ['paragraph', 'docs.editor.blockMenu.paragraph'],
                            ['heading1', 'docs.editor.blockMenu.heading1'],
                            ['heading2', 'docs.editor.blockMenu.heading2'],
                            ['heading3', 'docs.editor.blockMenu.heading3'],
                            ['bulletList', 'docs.editor.blockMenu.bulletList'],
                            ['orderedList', 'docs.editor.blockMenu.orderedList'],
                            ['taskList', 'docs.editor.blockMenu.taskList'],
                            ['blockquote', 'docs.editor.blockMenu.blockquote'],
                            ['callout', 'docs.editor.blockMenu.callout'],
                            ['toggleBlock', 'docs.editor.blockMenu.toggleBlock'],
                            ['codeBlock', 'docs.editor.blockMenu.codeBlock'],
                        ];
                        for (const [kind, key] of turnTargets) {
                            addItem(t(key), () => {
                                const nextNode = createTurnIntoNode(editor, block, kind);
                                if (!nextNode) return;
                                const tr = editor.state.tr.replaceWith(block.pos, block.end, nextNode);
                                tr.setSelection(
                                    Selection.near(tr.doc.resolve(Math.min(block.pos + 1, tr.doc.content.size))),
                                );
                                editor.view.dispatch(tr);
                                editor.commands.focus();
                            });
                        }

                        addSep();
                        addItem(
                            t('docs.editor.blockMenu.duplicate'),
                            () => {
                                const copy = block.node.copy(block.node.content);
                                const tr = editor.state.tr.insert(block.end, copy);
                                editor.view.dispatch(tr);
                            },
                            false,
                            'block-menu-duplicate',
                        );
                        addItem(
                            t('docs.editor.blockMenu.copyLinkToBlock'),
                            () => {
                                const headingId = block.dom.getAttribute('id') || `block-${block.index + 1}`;
                                const url = `${window.location.origin}${window.location.pathname}#${headingId}`;
                                void navigator.clipboard?.writeText(url).then(
                                    () => toast.success(t('docs.editor.blockMenu.linkToBlockCopied')),
                                    () => toast.error(t('docs.editor.copyFailed')),
                                );
                            },
                            false,
                            'block-menu-copy-link',
                        );

                        if (options.canComment() && options.onAddComment) {
                            const text = block.node.textContent.trim();
                            if (text) {
                                addItem(t('docs.editor.blockMenu.addComment'), () => {
                                    options.onAddComment?.({
                                        from: block.pos + 1,
                                        to: Math.max(block.pos + 1, block.end - 1),
                                        text,
                                    });
                                });
                            }
                        }

                        addSep();
                        addItem(
                            t('docs.editor.blockMenu.deleteBlock'),
                            () => {
                                const tr = editor.state.tr.delete(block.pos, block.end);
                                if (tr.doc.childCount === 0 && editor.state.schema.nodes.paragraph) {
                                    tr.insert(0, editor.state.schema.nodes.paragraph.create());
                                }
                                editor.view.dispatch(tr);
                            },
                            true,
                            'block-menu-delete',
                        );
                    };

                    addBtn.addEventListener('click', (e) => {
                        e.preventDefault();
                        e.stopPropagation();
                        if (!activeBlock || !editor.isEditable) return;
                        const { schema } = editor.state;
                        const para = schema.nodes.paragraph;
                        if (!para) return;
                        const isEmptyPara =
                            activeBlock.node.type.name === 'paragraph' && activeBlock.node.textContent.trim() === '';
                        if (isEmptyPara) {
                            const tr = editor.state.tr.insertText('/', activeBlock.pos + 1);
                            editor.view.dispatch(tr);
                            editor.commands.focus();
                        } else {
                            const tr = editor.state.tr.insert(activeBlock.end, para.create(null, schema.text('/')));
                            tr.setSelection(TextSelection.create(tr.doc, activeBlock.end + 2));
                            editor.view.dispatch(tr);
                            editor.commands.focus();
                        }
                    });

                    dragBtn.addEventListener('click', (e) => {
                        e.preventDefault();
                        e.stopPropagation();
                        if (!activeBlock || !editor.isEditable) return;
                        if (menuOpen) {
                            closeMenu();
                            return;
                        }
                        buildMenu(activeBlock);
                        const rect = dragBtn.getBoundingClientRect();
                        menu.style.left = `${Math.min(rect.left, window.innerWidth - 220)}px`;
                        menu.style.top = `${Math.min(rect.bottom + 4, window.innerHeight - 360)}px`;
                        menu.classList.remove('hidden');
                        menuOpen = true;
                    });

                    dragBtn.addEventListener('dragstart', (e) => {
                        if (!activeBlock || !editor.isEditable) return;
                        closeMenu();
                        const sel = NodeSelection.create(editorView.state.doc, activeBlock.pos);
                        editorView.dispatch(editorView.state.tr.setSelection(sel));
                        const slice = editorView.state.selection.content();
                        (
                            editorView as unknown as { dragging: { slice: typeof slice; move: boolean } | null }
                        ).dragging = {
                            slice,
                            move: true,
                        };
                        if (e.dataTransfer) {
                            e.dataTransfer.effectAllowed = 'move';
                            e.dataTransfer.setData('text/plain', activeBlock.node.textContent || 'block');
                            e.dataTransfer.setDragImage(activeBlock.dom, 16, 16);
                        }
                    });

                    dragBtn.addEventListener('dragend', () => {
                        (editorView as unknown as { dragging: unknown }).dragging = null;
                    });

                    const onMouseMove = (e: MouseEvent) => {
                        if (!editor.isEditable || menuOpen) return;
                        if (hideTimer !== null) {
                            window.clearTimeout(hideTimer);
                            hideTimer = null;
                        }
                        const block = findBlockByClientY(editorView, e.clientY);
                        if (block) positionGutter(block);
                    };

                    const onMouseLeave = (e: MouseEvent) => {
                        if (menuOpen) return;
                        const related = e.relatedTarget as Node | null;
                        if (related && (gutter.contains(related) || menu.contains(related))) return;
                        hideTimer = window.setTimeout(hideGutter, 160);
                    };

                    const onGutterEnter = () => {
                        if (hideTimer !== null) {
                            window.clearTimeout(hideTimer);
                            hideTimer = null;
                        }
                    };

                    const onDocClick = (e: MouseEvent) => {
                        if (menuOpen && !menu.contains(e.target as Node) && !dragBtn.contains(e.target as Node)) {
                            closeMenu();
                        }
                    };

                    const onScroll = () => {
                        if (menuOpen) closeMenu();
                        if (activeBlock && !gutter.classList.contains('hidden')) {
                            positionGutter(activeBlock);
                        }
                    };

                    const editorDom = editorView.dom;
                    editorDom.addEventListener('mousemove', onMouseMove);
                    editorDom.addEventListener('mouseleave', onMouseLeave);
                    gutter.addEventListener('mouseenter', onGutterEnter);
                    gutter.addEventListener('mouseleave', onMouseLeave);
                    document.addEventListener('click', onDocClick);
                    window.addEventListener('scroll', onScroll, true);

                    return {
                        update(view) {
                            if (!editor.isEditable) {
                                hideGutter();
                                closeMenu();
                                return;
                            }
                            if (view.hasFocus() && !menuOpen) {
                                const info = findTopLevelBlockAtPos(view.state.doc, view.state.selection.from);
                                if (info) {
                                    const dom = view.nodeDOM(info.pos);
                                    if (dom instanceof HTMLElement) {
                                        positionGutter({
                                            node: info.node,
                                            pos: info.pos,
                                            end: info.pos + info.node.nodeSize,
                                            index: info.index,
                                            dom,
                                        });
                                    }
                                }
                            }
                        },
                        destroy() {
                            if (hideTimer !== null) window.clearTimeout(hideTimer);
                            editorDom.removeEventListener('mousemove', onMouseMove);
                            editorDom.removeEventListener('mouseleave', onMouseLeave);
                            gutter.removeEventListener('mouseenter', onGutterEnter);
                            gutter.removeEventListener('mouseleave', onMouseLeave);
                            document.removeEventListener('click', onDocClick);
                            window.removeEventListener('scroll', onScroll, true);
                            gutter.remove();
                            menu.remove();
                        },
                    };
                },
            }),
        ];
    },
});
