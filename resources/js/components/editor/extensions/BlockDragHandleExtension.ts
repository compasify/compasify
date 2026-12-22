import { Fragment, type Node as PmNode } from '@tiptap/pm/model';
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
    gutterPlacement?: 'outside' | 'inside';
    showAddButton?: boolean;
    showCopyLink?: boolean;
    showSyncBlock?: boolean;
    showOnHoverOnly?: boolean;
    getPortalContainer?: () => HTMLElement | null;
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

function moveTopLevelBlockAtIndex(editor: Editor, currentIndex: number, direction: -1 | 1): boolean {
    const { state, view } = editor;
    const { doc } = state;
    if (currentIndex < 0 || currentIndex >= doc.childCount) return false;

    const targetIndex = currentIndex + direction;
    if (targetIndex < 0 || targetIndex >= doc.childCount) return false;

    const nodes: PmNode[] = [];
    for (let i = 0; i < doc.childCount; i++) {
        nodes.push(doc.child(i));
    }
    const [moved] = nodes.splice(currentIndex, 1);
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

function moveTopLevelBlock(editor: Editor, direction: -1 | 1): boolean {
    const current = findTopLevelBlockAtPos(editor.state.doc, editor.state.selection.from);
    if (!current) return false;
    return moveTopLevelBlockAtIndex(editor, current.index, direction);
}

function hasNestedSyncedBlock(node: PmNode): boolean {
    let found = node.type.name === 'syncedBlock';
    if (found) return true;
    node.descendants((child) => {
        if (child.type.name === 'syncedBlock') {
            found = true;
            return false;
        }
        return true;
    });
    return found;
}

function placeFixedAtViewport(el: HTMLElement, viewportLeft: number, viewportTop: number) {
    el.style.position = 'fixed';
    el.style.left = `${viewportLeft}px`;
    el.style.top = `${viewportTop}px`;
    const actual = el.getBoundingClientRect();
    const dx = actual.left - viewportLeft;
    const dy = actual.top - viewportTop;
    if (Math.abs(dx) > 0.5 || Math.abs(dy) > 0.5) {
        el.style.left = `${viewportLeft - dx}px`;
        el.style.top = `${viewportTop - dy}px`;
    }
}

function getPortalBounds(portal: HTMLElement) {
    const pad = 8;
    if (portal === document.body || portal === document.documentElement) {
        return {
            left: pad,
            top: pad,
            right: window.innerWidth - pad,
            bottom: window.innerHeight - pad,
        };
    }
    const rect = portal.getBoundingClientRect();
    return {
        left: Math.max(pad, rect.left + pad),
        top: Math.max(pad, rect.top + pad),
        right: Math.min(window.innerWidth - pad, rect.right - pad),
        bottom: Math.min(window.innerHeight - pad, rect.bottom - pad),
    };
}

function isRectClippedOut(editorDom: HTMLElement, rect: DOMRect): boolean {
    let cur = editorDom.parentElement;
    while (cur && cur !== document.body && cur !== document.documentElement) {
        const style = window.getComputedStyle(cur);
        if (/(auto|scroll|hidden|clip)/.test(style.overflowY)) {
            const box = cur.getBoundingClientRect();
            if (rect.top + 16 < box.top || rect.top + 4 > box.bottom) return true;
        }
        cur = cur.parentElement;
    }
    return false;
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

function supportsTurnIntoKind(editor: Editor, kind: string): boolean {
    const { nodes } = editor.state.schema;
    switch (kind) {
        case 'paragraph':
            return Boolean(nodes.paragraph);
        case 'heading1':
        case 'heading2':
        case 'heading3':
            return Boolean(nodes.heading);
        case 'bulletList':
            return Boolean(nodes.paragraph && nodes.listItem && nodes.bulletList);
        case 'orderedList':
            return Boolean(nodes.paragraph && nodes.listItem && nodes.orderedList);
        case 'taskList':
            return Boolean(nodes.paragraph && nodes.taskItem && nodes.taskList);
        case 'blockquote':
            return Boolean(nodes.paragraph && nodes.blockquote);
        case 'callout':
            return Boolean(nodes.paragraph && nodes.callout);
        case 'toggleBlock':
            return Boolean(nodes.paragraph && nodes.toggleBlock);
        case 'codeBlock':
            return Boolean(nodes.codeBlock);
        default:
            return false;
    }
}

const TURN_TARGETS: Array<[string, TranslationKey]> = [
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

export const BlockDragHandleExtension = Extension.create<BlockDragHandleOptions>({
    name: 'docBlockDragHandle',

    addOptions() {
        return {
            getTranslate: () => (key) => key,
            canComment: () => false,
            onAddComment: undefined,
            gutterPlacement: 'outside',
            showAddButton: true,
            showCopyLink: true,
            showSyncBlock: true,
            showOnHoverOnly: true,
            getPortalContainer: undefined,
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

                    const showAddButton = options.showAddButton !== false;
                    const showOnHoverOnly = options.showOnHoverOnly !== false;
                    let activeBlock: TopLevelBlockInfo | null = null;
                    let menuOpen = false;
                    let hideTimer: number | null = null;
                    let submenuHideTimer: number | null = null;
                    let portal: HTMLElement = document.body;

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
                        'doc-block-menu hidden fixed w-48 rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-1 text-xs text-[var(--text-primary)] shadow-lg';
                    menu.setAttribute('data-testid', 'block-action-menu');
                    menu.style.zIndex = '60';

                    const submenu = document.createElement('div');
                    submenu.className =
                        'doc-block-menu hidden fixed max-h-72 w-48 overflow-y-auto rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-1 text-xs text-[var(--text-primary)] shadow-lg';
                    submenu.setAttribute('data-testid', 'block-turn-into-submenu');
                    submenu.style.zIndex = '61';

                    if (showAddButton) gutter.append(addBtn, dragBtn);
                    else gutter.append(dragBtn);

                    const ensureMounted = () => {
                        const target =
                            options.getPortalContainer?.() ??
                            (editorView.dom.closest('[role="dialog"]') as HTMLElement | null) ??
                            document.body;
                        if (gutter.parentElement !== target) {
                            portal = target;
                            portal.append(gutter, menu, submenu);
                        }
                    };
                    ensureMounted();

                    const cancelSubmenuHide = () => {
                        if (submenuHideTimer !== null) {
                            window.clearTimeout(submenuHideTimer);
                            submenuHideTimer = null;
                        }
                    };

                    const closeSubmenu = () => {
                        cancelSubmenuHide();
                        submenu.classList.add('hidden');
                        submenu.innerHTML = '';
                    };

                    const scheduleSubmenuClose = () => {
                        cancelSubmenuHide();
                        submenuHideTimer = window.setTimeout(closeSubmenu, 140);
                    };

                    const closeMenu = () => {
                        menuOpen = false;
                        closeSubmenu();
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
                        ensureMounted();
                        const rect = block.dom.getBoundingClientRect();
                        const editorRect = editorView.dom.getBoundingClientRect();
                        if (
                            rect.height === 0 ||
                            rect.bottom < editorRect.top ||
                            rect.top > editorRect.bottom ||
                            isRectClippedOut(editorView.dom, rect)
                        ) {
                            hideGutter();
                            return;
                        }
                        activeBlock = block;
                        const gutterWidth = showAddButton ? 52 : 28;
                        const viewportLeft =
                            options.gutterPlacement === 'inside'
                                ? editorRect.left + 5
                                : Math.max(8, editorRect.left - gutterWidth);
                        const viewportTop = rect.top + Math.min(2, Math.max(0, (rect.height - 24) / 2));

                        const t = options.getTranslate();
                        if (showAddButton) {
                            addBtn.title = t('docs.editor.blockMenu.addBlockBelow');
                            addBtn.setAttribute('aria-label', addBtn.title);
                        }
                        dragBtn.title = t('docs.editor.blockMenu.dragToReorder');
                        dragBtn.setAttribute('aria-label', dragBtn.title);

                        gutter.style.zIndex = '40';
                        gutter.classList.remove('hidden');
                        placeFixedAtViewport(gutter, viewportLeft, viewportTop);
                    };

                    const buildMenu = (block: TopLevelBlockInfo) => {
                        const t = options.getTranslate();
                        menu.innerHTML = '';
                        closeSubmenu();

                        const createButton = (
                            label: string,
                            onSelect: () => void,
                            opts?: { danger?: boolean; disabled?: boolean; testId?: string; hasSubmenu?: boolean },
                        ) => {
                            const btn = document.createElement('button');
                            btn.type = 'button';
                            btn.disabled = Boolean(opts?.disabled);
                            if (opts?.testId) btn.setAttribute('data-testid', opts.testId);
                            btn.className = `flex w-full items-center justify-between gap-2 rounded px-2 py-1.5 text-left transition-colors ${
                                opts?.disabled
                                    ? 'cursor-not-allowed text-[var(--text-muted)] opacity-50'
                                    : opts?.danger
                                      ? 'cursor-pointer text-[var(--danger-fg)] hover:bg-[var(--danger-bg)]'
                                      : 'cursor-pointer hover:bg-[var(--bg-hover)]'
                            }`;
                            const textSpan = document.createElement('span');
                            textSpan.textContent = label;
                            btn.appendChild(textSpan);
                            if (opts?.hasSubmenu) {
                                const caret = document.createElement('span');
                                caret.textContent = '›';
                                caret.className = 'text-sm leading-none text-[var(--text-muted)]';
                                btn.appendChild(caret);
                            }
                            if (!opts?.disabled) {
                                btn.addEventListener('click', (e) => {
                                    e.stopPropagation();
                                    if (!opts?.hasSubmenu) closeMenu();
                                    onSelect();
                                });
                            }
                            return btn;
                        };

                        const addItem = (
                            label: string,
                            onSelect: () => void,
                            opts?: { danger?: boolean; disabled?: boolean; testId?: string },
                        ) => {
                            const btn = createButton(label, onSelect, opts);
                            btn.addEventListener('mouseenter', scheduleSubmenuClose);
                            menu.appendChild(btn);
                        };

                        const addSep = () => {
                            if (!menu.lastElementChild || menu.lastElementChild.getAttribute('data-sep') === '1') {
                                return;
                            }
                            const sep = document.createElement('div');
                            sep.setAttribute('data-sep', '1');
                            sep.className = 'my-1 h-px bg-[var(--border-subtle)]';
                            menu.appendChild(sep);
                        };

                        const availableTargets =
                            block.node.type.name === 'syncedBlock'
                                ? []
                                : TURN_TARGETS.filter(([kind]) => supportsTurnIntoKind(editor, kind));

                        if (availableTargets.length > 0) {
                            const openSubmenu = (trigger: HTMLButtonElement) => {
                                cancelSubmenuHide();
                                submenu.innerHTML = '';
                                for (const [kind, key] of availableTargets) {
                                    const itemBtn = createButton(t(key), () => {
                                        const nextNode = createTurnIntoNode(editor, block, kind);
                                        if (!nextNode) return;
                                        const tr = editor.state.tr.replaceWith(block.pos, block.end, nextNode);
                                        tr.setSelection(
                                            Selection.near(
                                                tr.doc.resolve(Math.min(block.pos + 1, tr.doc.content.size)),
                                            ),
                                        );
                                        editor.view.dispatch(tr);
                                        editor.commands.focus();
                                    });
                                    submenu.appendChild(itemBtn);
                                }
                                submenu.classList.remove('hidden');
                                const bounds = getPortalBounds(portal);
                                const triggerRect = trigger.getBoundingClientRect();
                                const subRect = submenu.getBoundingClientRect();
                                const subWidth = subRect.width || 192;
                                const subHeight = subRect.height || Math.min(288, availableTargets.length * 30 + 12);
                                const prefersRight = triggerRect.right + 4 + subWidth <= bounds.right;
                                const viewportLeft = prefersRight
                                    ? triggerRect.right + 4
                                    : Math.max(bounds.left, triggerRect.left - subWidth - 4);
                                const viewportTop = Math.max(
                                    bounds.top,
                                    Math.min(triggerRect.top - 4, bounds.bottom - subHeight),
                                );
                                placeFixedAtViewport(submenu, viewportLeft, viewportTop);
                            };

                            const turnBtn = createButton(
                                t('docs.editor.blockMenu.turnInto'),
                                () => {
                                    if (submenu.classList.contains('hidden')) openSubmenu(turnBtn);
                                    else closeSubmenu();
                                },
                                { testId: 'block-menu-turn-into', hasSubmenu: true },
                            );
                            turnBtn.addEventListener('mouseenter', () => openSubmenu(turnBtn));
                            turnBtn.addEventListener('mouseleave', scheduleSubmenuClose);
                            menu.appendChild(turnBtn);
                        }

                        const syncedBlockType = editor.state.schema.nodes.syncedBlock;
                        if (
                            options.showSyncBlock !== false &&
                            syncedBlockType &&
                            !hasNestedSyncedBlock(block.node) &&
                            syncedBlockType.validContent(Fragment.from(block.node))
                        ) {
                            addItem(
                                t('docs.editor.blockMenu.syncBlock'),
                                () => {
                                    const wrapped = syncedBlockType.create(
                                        { sync_group_id: '', can_edit: true },
                                        block.node,
                                    );
                                    const tr = editor.state.tr.replaceWith(block.pos, block.end, wrapped);
                                    tr.setSelection(
                                        Selection.near(tr.doc.resolve(Math.min(block.pos + 2, tr.doc.content.size))),
                                    );
                                    editor.view.dispatch(tr);
                                    editor.commands.focus();
                                },
                                { testId: 'block-menu-sync' },
                            );
                        }

                        addSep();
                        addItem(
                            t('docs.editor.blockMenu.moveUp'),
                            () => {
                                moveTopLevelBlockAtIndex(editor, block.index, -1);
                                editor.commands.focus();
                            },
                            { disabled: block.index === 0, testId: 'block-menu-move-up' },
                        );
                        addItem(
                            t('docs.editor.blockMenu.moveDown'),
                            () => {
                                moveTopLevelBlockAtIndex(editor, block.index, 1);
                                editor.commands.focus();
                            },
                            {
                                disabled: block.index >= editor.state.doc.childCount - 1,
                                testId: 'block-menu-move-down',
                            },
                        );
                        addItem(
                            t('docs.editor.blockMenu.duplicate'),
                            () => {
                                const copy = block.node.copy(block.node.content);
                                const tr = editor.state.tr.insert(block.end, copy);
                                editor.view.dispatch(tr);
                            },
                            { testId: 'block-menu-duplicate' },
                        );
                        if (options.showCopyLink !== false) {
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
                                { testId: 'block-menu-copy-link' },
                            );
                        }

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
                            { danger: true, testId: 'block-menu-delete' },
                        );
                    };

                    submenu.addEventListener('mouseenter', cancelSubmenuHide);
                    submenu.addEventListener('mouseleave', scheduleSubmenuClose);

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
                        ensureMounted();
                        buildMenu(activeBlock);
                        menu.classList.remove('hidden');
                        const bounds = getPortalBounds(portal);
                        const rect = dragBtn.getBoundingClientRect();
                        const menuRect = menu.getBoundingClientRect();
                        const menuWidth = menuRect.width || 192;
                        const menuHeight = menuRect.height || 220;
                        const viewportLeft = Math.max(bounds.left, Math.min(rect.left, bounds.right - menuWidth));
                        const fitsBelow = rect.bottom + 4 + menuHeight <= bounds.bottom;
                        const viewportTop = fitsBelow
                            ? rect.bottom + 4
                            : Math.max(bounds.top, rect.top - menuHeight - 4);
                        placeFixedAtViewport(menu, viewportLeft, viewportTop);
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

                    let pointerX: number | null = null;
                    let pointerY: number | null = null;

                    const onTyping = (e: KeyboardEvent) => {
                        if (menuOpen) return;
                        const isShortcut = e.metaKey || (e.ctrlKey && !e.altKey);
                        const isTextKey =
                            e.key.length === 1 ||
                            ['Backspace', 'Delete', 'Enter', 'Tab', 'Process'].includes(e.key) ||
                            e.isComposing;
                        if (!isShortcut && isTextKey) hideGutter();
                    };

                    const onMouseMove = (e: MouseEvent) => {
                        if (!editor.isEditable || menuOpen) return;
                        // Some browsers emit mousemove when content reflows under a resting pointer.
                        if (e.clientX === pointerX && e.clientY === pointerY) return;
                        pointerX = e.clientX;
                        pointerY = e.clientY;
                        if (hideTimer !== null) {
                            window.clearTimeout(hideTimer);
                            hideTimer = null;
                        }
                        const block = findBlockByClientY(editorView, e.clientY);
                        if (block) positionGutter(block);
                        else hideGutter();
                    };

                    const onMouseLeave = (e: MouseEvent) => {
                        if (menuOpen) return;
                        const related = e.relatedTarget as Node | null;
                        if (
                            related &&
                            (gutter.contains(related) || menu.contains(related) || submenu.contains(related))
                        ) {
                            return;
                        }
                        hideTimer = window.setTimeout(hideGutter, 160);
                    };

                    const onGutterEnter = () => {
                        if (hideTimer !== null) {
                            window.clearTimeout(hideTimer);
                            hideTimer = null;
                        }
                    };

                    const onDocClick = (e: MouseEvent) => {
                        const target = e.target as Node;
                        if (
                            menuOpen &&
                            !menu.contains(target) &&
                            !submenu.contains(target) &&
                            !dragBtn.contains(target)
                        ) {
                            closeMenu();
                        }
                    };

                    const onKeyDown = (e: KeyboardEvent) => {
                        if (e.key === 'Escape' && menuOpen) {
                            e.preventDefault();
                            e.stopPropagation();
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
                    editorDom.addEventListener('keydown', onTyping, true);
                    editorDom.addEventListener('mousemove', onMouseMove);
                    editorDom.addEventListener('mouseleave', onMouseLeave);
                    gutter.addEventListener('mouseenter', onGutterEnter);
                    gutter.addEventListener('mouseleave', onMouseLeave);
                    document.addEventListener('click', onDocClick);
                    document.addEventListener('keydown', onKeyDown, true);
                    window.addEventListener('scroll', onScroll, true);

                    return {
                        update(view) {
                            if (!editor.isEditable) {
                                hideGutter();
                                closeMenu();
                                return;
                            }
                            if (menuOpen) return;
                            if (activeBlock && !gutter.classList.contains('hidden')) {
                                const refreshed = findTopLevelBlockAtPos(view.state.doc, activeBlock.pos);
                                const dom = refreshed ? view.nodeDOM(refreshed.pos) : null;
                                if (refreshed && dom instanceof HTMLElement) {
                                    positionGutter({
                                        node: refreshed.node,
                                        pos: refreshed.pos,
                                        end: refreshed.pos + refreshed.node.nodeSize,
                                        index: refreshed.index,
                                        dom,
                                    });
                                } else {
                                    hideGutter();
                                }
                            } else if (!showOnHoverOnly && view.hasFocus()) {
                                const info = findTopLevelBlockAtPos(view.state.doc, view.state.selection.from);
                                const dom = info ? view.nodeDOM(info.pos) : null;
                                if (info && dom instanceof HTMLElement) {
                                    positionGutter({
                                        node: info.node,
                                        pos: info.pos,
                                        end: info.pos + info.node.nodeSize,
                                        index: info.index,
                                        dom,
                                    });
                                }
                            }
                        },
                        destroy() {
                            if (hideTimer !== null) window.clearTimeout(hideTimer);
                            cancelSubmenuHide();
                            editorDom.removeEventListener('keydown', onTyping, true);
                            editorDom.removeEventListener('mousemove', onMouseMove);
                            editorDom.removeEventListener('mouseleave', onMouseLeave);
                            gutter.removeEventListener('mouseenter', onGutterEnter);
                            gutter.removeEventListener('mouseleave', onMouseLeave);
                            document.removeEventListener('click', onDocClick);
                            document.removeEventListener('keydown', onKeyDown, true);
                            window.removeEventListener('scroll', onScroll, true);
                            gutter.remove();
                            menu.remove();
                            submenu.remove();
                        },
                    };
                },
            }),
        ];
    },
});
