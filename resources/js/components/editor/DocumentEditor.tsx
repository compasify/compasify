import CodeBlockLowlight from '@tiptap/extension-code-block-lowlight';
import Image from '@tiptap/extension-image';
import Placeholder from '@tiptap/extension-placeholder';
import { Table } from '@tiptap/extension-table';
import { TableCell } from '@tiptap/extension-table-cell';
import { TableHeader } from '@tiptap/extension-table-header';
import { TableRow } from '@tiptap/extension-table-row';
import TaskItem from '@tiptap/extension-task-item';
import TaskList from '@tiptap/extension-task-list';
import { closeHistory } from '@tiptap/pm/history';
import { NodeSelection, PluginKey } from '@tiptap/pm/state';
import { type Editor, EditorContent, Extension, useEditor, useEditorState } from '@tiptap/react';
import { BubbleMenu } from '@tiptap/react/menus';
import StarterKit from '@tiptap/starter-kit';
import Suggestion, { type SuggestionProps } from '@tiptap/suggestion';
import {
    Bold,
    CheckSquare,
    ChevronsDownUp,
    Code,
    Code2,
    Columns3,
    Copy,
    FilePlus2,
    GitBranch,
    Heading1,
    Heading2,
    Heading3,
    ImagePlus,
    Italic,
    Lightbulb,
    List,
    ListOrdered,
    ListTree,
    MessageSquarePlus,
    Minus,
    Paperclip,
    Quote,
    Rows3,
    Sigma,
    Strikethrough,
    Table as TableIcon,
    Tag,
    Trash2,
} from 'lucide-react';
import { forwardRef, useEffect, useImperativeHandle, useMemo, useRef, useState } from 'react';
import { toast } from 'sonner';
import { IssueTypeIcon } from '@/components/icons/JiraIcons';
import { Button } from '@/components/ui/button';
import { Command, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList } from '@/components/ui/command';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Separator } from '@/components/ui/separator';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { type TranslationKey, useTranslation } from '@/i18n';
import { docsUpload } from '@/lib/docsApi';
import { looksLikeMarkdown, markdownToTipTap, normalizeDocContent, tipTapSliceToMarkdown } from '@/lib/markdownAst';
import type { IssueSearchItem, PageAssetDto, PageTreeItem, TipTapDoc } from '@/types/docs';
import { BlockDragHandleExtension } from './extensions/BlockDragHandleExtension';
import { CALLOUT_DEFAULT_ICONS, CalloutNode } from './extensions/CalloutNode';
import { CommentHighlightMark } from './extensions/CommentHighlightMark';
import { FootnoteDefinitionNode, FootnoteReferenceNode } from './extensions/FootnoteNodes';
import { IssueEmbedNode } from './extensions/IssueEmbedNode';
import { MarkdownClipboardPlugin } from './extensions/MarkdownClipboardPlugin';
import { MarkdownInputRules } from './extensions/MarkdownInputRules';
import { MathBlockNode, MathInlineNode } from './extensions/MathNodes';
import { MediaEmbedNode } from './extensions/MediaEmbedNode';
import { PageEmbedNode } from './extensions/PageEmbedNode';
import { StatusBadgeNode } from './extensions/StatusBadgeNode';
import { HeadingIdsExtension, TocBlockNode } from './extensions/TocBlockNode';
import { ToggleBlockNode } from './extensions/ToggleBlockNode';
import { WikiLinkSuggestion } from './extensions/WikiLinkSuggestion';
import {
    createSuggestionRenderer,
    CustomMention,
    isSmartLinkCandidate,
    lowlight,
    mentionSuggestion,
    type PopupRef,
    resolveSmartLink,
    SLASH_ITEMS,
    SlashCommandExtension,
    type SlashItem,
    SmartLinkNode,
} from './TipTapEditor';

const MAX_ASSET_BYTES = 16 * 1024 * 1024;
const PLAIN_LANGUAGE = 'plaintext';

function isSimpleHtmlWrapper(html: string): boolean {
    if (!html.trim()) return true;
    return !/<(h[1-6]|table|ul|ol|li|blockquote|strong|b|em|i|a\s|img)\b/i.test(html);
}

export type DocumentEditorSelection = { from: number; to: number; text: string };

const IssueSuggestionList = forwardRef<PopupRef, SuggestionProps<IssueSearchItem>>((props, ref) => {
    const { t } = useTranslation();
    const [selectedIndex, setSelectedIndex] = useState(0);

    useEffect(() => {
        setSelectedIndex(0);
    }, [props.items]);

    const selectItem = (index: number) => {
        const item = props.items[index];
        if (item) props.command(item);
    };

    useImperativeHandle(ref, () => ({
        onKeyDown: ({ event }) => {
            if (event.key === 'ArrowUp') {
                setSelectedIndex((prev) => (prev + props.items.length - 1) % Math.max(props.items.length, 1));
                return true;
            }
            if (event.key === 'ArrowDown') {
                setSelectedIndex((prev) => (prev + 1) % Math.max(props.items.length, 1));
                return true;
            }
            if (event.key === 'Enter') {
                if (props.items.length === 0) return false;
                selectItem(selectedIndex);
                return true;
            }
            return false;
        },
    }));

    return (
        <div
            data-testid="issue-suggestion-menu"
            className="z-50 max-h-72 w-80 overflow-y-auto rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-1 shadow-lg"
        >
            {props.items.length === 0 ? (
                <div className="px-2.5 py-2 text-xs text-[var(--text-muted)]">
                    {props.query.trim() ? t('docs.editor.noIssuesFound') : t('docs.editor.typeToSearchIssues')}
                </div>
            ) : (
                props.items.map((item, idx) => {
                    const statusName =
                        item.status && typeof item.status === 'object' ? item.status.name : (item.status ?? '');
                    const type = item.issue_type && typeof item.issue_type === 'object' ? item.issue_type : null;
                    return (
                        <button
                            key={item.id}
                            type="button"
                            onClick={() => selectItem(idx)}
                            className={`flex w-full cursor-pointer items-center gap-2 rounded-md px-2.5 py-1.5 text-left text-xs ${
                                idx === selectedIndex
                                    ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                    : 'text-[var(--text-primary)] hover:bg-[var(--bg-hover)]'
                            }`}
                        >
                            <IssueTypeIcon slug={type?.slug} color={type?.color} size={14} />
                            <span className="shrink-0 font-mono font-semibold">{item.key}</span>
                            <span className="min-w-0 flex-1 truncate">{item.summary}</span>
                            {statusName && (
                                <span className="shrink-0 rounded bg-[var(--bg-subtle)] px-1 text-[10px] text-[var(--text-muted)]">
                                    {statusName}
                                </span>
                            )}
                        </button>
                    );
                })
            )}
        </div>
    );
});
IssueSuggestionList.displayName = 'IssueSuggestionList';

const issueSuggestionKey = new PluginKey('docIssueSuggestion');

const IssueSuggestionExtension = Extension.create({
    name: 'docIssueSuggestion',
    addProseMirrorPlugins() {
        return [
            Suggestion<IssueSearchItem>({
                editor: this.editor,
                pluginKey: issueSuggestionKey,
                char: '#',
                startOfLine: false,
                allow: ({ editor }) => editor.isEditable,
                items: async ({ query }) => {
                    if (!query.trim()) return [];
                    try {
                        const res = await fetch(`/docs/issue-search?q=${encodeURIComponent(query)}`, {
                            headers: { Accept: 'application/json' },
                        });
                        if (!res.ok) return [];
                        const data = (await res.json()) as { issues?: IssueSearchItem[] };
                        return data.issues ?? [];
                    } catch {
                        return [];
                    }
                },
                command: ({ editor, range, props }) => {
                    editor
                        .chain()
                        .focus()
                        .deleteRange(range)
                        .insertContent([
                            { type: 'issueEmbed', attrs: { issue_id: props.id, issue_key: props.key } },
                            { type: 'text', text: ' ' },
                        ])
                        .run();
                },
                render: createSuggestionRenderer(IssueSuggestionList),
            }),
        ];
    },
});

function ToolbarButton({
    active = false,
    label,
    onClick,
    children,
    testId,
}: {
    active?: boolean;
    label: string;
    onClick: () => void;
    children: React.ReactNode;
    testId?: string;
}) {
    return (
        <Tooltip>
            <TooltipTrigger asChild>
                <Button
                    type="button"
                    variant="ghost"
                    size="icon"
                    aria-label={label}
                    aria-pressed={active}
                    data-testid={testId}
                    onMouseDown={(e) => e.preventDefault()}
                    onClick={onClick}
                    className={`h-7 w-7 ${active ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]' : 'text-[var(--text-secondary)]'}`}
                >
                    {children}
                </Button>
            </TooltipTrigger>
            <TooltipContent>{label}</TooltipContent>
        </Tooltip>
    );
}

export function DocumentEditor({
    pageId,
    initialContent,
    editable,
    pages,
    canComment,
    canCreateIssue,
    focusMode = false,
    onChange,
    onEditorReady,
    onAddComment,
    onCreateIssue,
    onCommentAnchorClick,
    onAssetUploaded,
}: {
    pageId: number;
    initialContent: TipTapDoc | null;
    editable: boolean;
    pages: PageTreeItem[];
    canComment: boolean;
    canCreateIssue: boolean;
    focusMode?: boolean;
    onChange: (doc: TipTapDoc) => void;
    onEditorReady?: (editor: Editor | null) => void;
    onAddComment?: (selection: DocumentEditorSelection) => void;
    onCreateIssue?: (selection: DocumentEditorSelection) => void;
    onCommentAnchorClick?: (anchorId: string) => void;
    onAssetUploaded?: (asset: PageAssetDto) => void;
}) {
    const { t } = useTranslation();
    const tRef = useRef(t);
    tRef.current = t;
    const editorRef = useRef<Editor | null>(null);
    const imageInputRef = useRef<HTMLInputElement>(null);
    const fileInputRef = useRef<HTMLInputElement>(null);
    const [pagePickerOpen, setPagePickerOpen] = useState(false);
    const plainPasteRef = useRef(false);
    const plainPasteTimerRef = useRef<number | null>(null);
    const pagesRef = useRef(pages);
    pagesRef.current = pages;
    const callbacks = useRef({
        onChange,
        onAddComment,
        onCommentAnchorClick,
        onAssetUploaded,
        pageId,
        canComment,
    });
    callbacks.current = {
        onChange,
        onAddComment,
        onCommentAnchorClick,
        onAssetUploaded,
        pageId,
        canComment,
    };

    const uploadFiles = async (files: File[]) => {
        for (const file of files) {
            if (file.size > MAX_ASSET_BYTES) {
                toast.error(tRef.current('docs.assets.tooLarge'));
                continue;
            }
            const res = await docsUpload<PageAssetDto>(`/docs/${callbacks.current.pageId}/assets`, file);
            if (!res.ok || !res.data) {
                toast.error(res.message ?? tRef.current('docs.assets.uploadFailed'));
                continue;
            }
            const asset = res.data;
            callbacks.current.onAssetUploaded?.(asset);
            const ed = editorRef.current;
            if (!ed) continue;
            if (asset.kind === 'image') {
                ed.chain().focus().setImage({ src: asset.url, alt: asset.filename }).run();
            } else {
                ed.chain()
                    .focus()
                    .insertContent({
                        type: 'mediaEmbed',
                        attrs: { src: asset.url, kind: asset.kind, filename: asset.filename, asset_id: asset.id },
                    })
                    .run();
            }
        }
    };
    const uploadRef = useRef(uploadFiles);
    uploadRef.current = uploadFiles;

    const slashItems = useMemo<SlashItem[]>(() => {
        const byKey = (key: TranslationKey) => SLASH_ITEMS.find((item) => item.titleKey === key);
        const pick = (key: TranslationKey) => {
            const item = byKey(key);
            return item ? [item] : [];
        };
        return [
            ...pick('ui.cmdHeading1'),
            ...pick('ui.cmdHeading2'),
            {
                id: 'heading3',
                titleKey: 'docs.editor.cmdHeading3',
                descriptionKey: 'docs.editor.cmdHeading3Desc',
                command: (editor, range) => editor.chain().focus().deleteRange(range).setHeading({ level: 3 }).run(),
            },
            ...pick('ui.cmdBulletList'),
            {
                id: 'orderedList',
                titleKey: 'ui.cmdOrderedList',
                descriptionKey: 'docs.editor.cmdOrderedListDesc',
                command: (editor, range) => editor.chain().focus().deleteRange(range).toggleOrderedList().run(),
            },
            ...pick('ui.cmdChecklist'),
            {
                id: 'callout',
                titleKey: 'docs.editor.cmdCallout',
                descriptionKey: 'docs.editor.cmdCalloutDesc',
                command: (editor, range) =>
                    editor
                        .chain()
                        .focus()
                        .deleteRange(range)
                        .insertContent({
                            type: 'callout',
                            attrs: { tone: 'info', icon: CALLOUT_DEFAULT_ICONS.info },
                            content: [{ type: 'paragraph' }],
                        })
                        .run(),
            },
            {
                id: 'toggle',
                titleKey: 'docs.editor.cmdToggle',
                descriptionKey: 'docs.editor.cmdToggleDesc',
                command: (editor, range) =>
                    editor
                        .chain()
                        .focus()
                        .deleteRange(range)
                        .insertContent({
                            type: 'toggleBlock',
                            attrs: { title: '', open: true },
                            content: [{ type: 'paragraph' }],
                        })
                        .run(),
            },
            ...pick('ui.cmdCodeBlock'),
            ...pick('ui.cmdTable'),
            ...pick('ui.cmdBlockquote'),
            ...pick('ui.cmdDivider'),
            {
                id: 'toc',
                titleKey: 'docs.editor.cmdToc',
                descriptionKey: 'docs.editor.cmdTocDesc',
                command: (editor, range) =>
                    editor.chain().focus().deleteRange(range).insertContent({ type: 'tocBlock' }).run(),
            },
            {
                id: 'image',
                titleKey: 'ui.cmdUploadImage',
                descriptionKey: 'docs.editor.cmdImageDesc',
                command: (editor, range) => {
                    editor.chain().focus().deleteRange(range).run();
                    imageInputRef.current?.click();
                },
            },
            {
                id: 'file',
                titleKey: 'docs.editor.cmdFile',
                descriptionKey: 'docs.editor.cmdFileDesc',
                command: (editor, range) => {
                    editor.chain().focus().deleteRange(range).run();
                    fileInputRef.current?.click();
                },
            },
            {
                id: 'issue',
                titleKey: 'docs.editor.cmdIssue',
                descriptionKey: 'docs.editor.cmdIssueDesc',
                command: (editor, range) => editor.chain().focus().deleteRange(range).insertContent('#').run(),
            },
            {
                id: 'page',
                titleKey: 'docs.editor.cmdPage',
                descriptionKey: 'docs.editor.cmdPageDesc',
                command: (editor, range) => {
                    editor.chain().focus().deleteRange(range).run();
                    setPagePickerOpen(true);
                },
            },
            {
                id: 'statusBadge',
                titleKey: 'docs.editor.cmdStatusBadge',
                descriptionKey: 'docs.editor.cmdStatusBadgeDesc',
                command: (editor, range) =>
                    editor
                        .chain()
                        .focus()
                        .deleteRange(range)
                        .insertContent({ type: 'statusBadge', attrs: { label: 'In Progress', color: 'blue' } })
                        .run(),
            },
            {
                id: 'mathBlock',
                titleKey: 'docs.editor.cmdMathBlock',
                descriptionKey: 'docs.editor.cmdMathBlockDesc',
                command: (editor, range) =>
                    editor
                        .chain()
                        .focus()
                        .deleteRange(range)
                        .insertContent({ type: 'mathBlock', attrs: { latex: '' } })
                        .run(),
            },
            {
                id: 'mermaid',
                titleKey: 'docs.editor.cmdMermaid',
                descriptionKey: 'docs.editor.cmdMermaidDesc',
                command: (editor, range) =>
                    editor.chain().focus().deleteRange(range).setCodeBlock({ language: 'mermaid' }).run(),
            },
        ];
    }, []);
    const slashItemsRef = useRef(slashItems);
    slashItemsRef.current = slashItems;

    const editor = useEditor({
        editable,
        extensions: [
            StarterKit.configure({ codeBlock: false, link: { openOnClick: !editable, autolink: true } }),
            Placeholder.configure({
                placeholder: ({ node }) =>
                    node.type.name === 'heading'
                        ? tRef.current('docs.editor.headingPlaceholder')
                        : tRef.current('docs.editor.placeholder'),
            }),
            TaskList,
            TaskItem.configure({ nested: true }),
            Table.configure({ resizable: true }),
            TableRow,
            TableHeader,
            TableCell,
            Image.configure({ inline: false, allowBase64: false }),
            CodeBlockLowlight.configure({ lowlight }),
            SmartLinkNode,
            CalloutNode,
            ToggleBlockNode,
            TocBlockNode,
            IssueEmbedNode,
            PageEmbedNode,
            MediaEmbedNode,
            StatusBadgeNode,
            MathInlineNode,
            MathBlockNode,
            FootnoteReferenceNode,
            FootnoteDefinitionNode,
            CommentHighlightMark,
            HeadingIdsExtension,
            MarkdownInputRules,
            MarkdownClipboardPlugin,
            BlockDragHandleExtension.configure({
                getTranslate: () => tRef.current,
                canComment: () => callbacks.current.canComment,
                onAddComment: (sel) => callbacks.current.onAddComment?.(sel),
            }),
            CustomMention.configure({
                HTMLAttributes: { class: 'tiptap-mention' },
                suggestion: mentionSuggestion,
            }),
            SlashCommandExtension.configure({
                getTranslate: () => tRef.current,
                getItems: () => slashItemsRef.current,
            }),
            IssueSuggestionExtension,
            WikiLinkSuggestion.configure({
                getCurrentPageId: () => callbacks.current.pageId,
                getLocalPages: () => pagesRef.current,
            }),
        ],
        content: normalizeDocContent(initialContent),
        onUpdate: ({ editor: ed }) => {
            callbacks.current.onChange(ed.getJSON() as TipTapDoc);
        },
        editorProps: {
            attributes: {
                class: 'tiptap-prose doc-prose focus:outline-none min-h-[50vh] pb-32',
                'data-testid': 'doc-editor-content',
            },
            handleKeyDown: (_view, event) => {
                if ((event.metaKey || event.ctrlKey) && event.shiftKey && event.key.toLowerCase() === 'v') {
                    plainPasteRef.current = true;
                    if (plainPasteTimerRef.current !== null) window.clearTimeout(plainPasteTimerRef.current);
                    plainPasteTimerRef.current = window.setTimeout(() => {
                        plainPasteRef.current = false;
                    }, 1500);
                }
                return false;
            },
            handleClick: (_view, _pos, event) => {
                const target = event.target as HTMLElement | null;
                const anchor = target?.closest?.('[data-anchor-id]');
                const anchorId = anchor?.getAttribute('data-anchor-id');
                if (anchorId) {
                    callbacks.current.onCommentAnchorClick?.(anchorId);
                }
                return false;
            },
            handlePaste: (view, event) => {
                const ed = editorRef.current;
                if (!ed?.isEditable) return false;

                if (plainPasteRef.current) {
                    plainPasteRef.current = false;
                    if (plainPasteTimerRef.current !== null) {
                        window.clearTimeout(plainPasteTimerRef.current);
                        plainPasteTimerRef.current = null;
                    }
                    const raw = event.clipboardData?.getData('text/plain') ?? '';
                    if (raw) {
                        event.preventDefault();
                        const { from, to } = view.state.selection;
                        view.dispatch(view.state.tr.insertText(raw, from, to));
                        return true;
                    }
                    return false;
                }

                const files = Array.from(event.clipboardData?.files ?? []);
                if (files.length > 0) {
                    event.preventDefault();
                    void uploadRef.current(files);
                    return true;
                }

                const insideCodeBlock = view.state.selection.$from.parent.type.name === 'codeBlock';
                if (insideCodeBlock) return false;

                const rawPlain = event.clipboardData?.getData('text/plain') ?? '';
                const trimmedText = rawPlain.trim();
                if (trimmedText && isSmartLinkCandidate(trimmedText)) {
                    event.preventDefault();
                    void resolveSmartLink(trimmedText).then((meta) => {
                        const current = editorRef.current;
                        if (!current) return;
                        if (meta) {
                            current
                                .chain()
                                .focus()
                                .insertContent({
                                    type: 'smartLink',
                                    attrs: {
                                        url: meta.url,
                                        kind: meta.kind,
                                        title: meta.title,
                                        description: meta.description,
                                        site_name: meta.site_name,
                                        icon_url: meta.icon_url,
                                        image_url: meta.image_url,
                                        provider_label: meta.provider_label,
                                    },
                                })
                                .run();
                        } else {
                            current.chain().focus().insertContent(trimmedText).run();
                        }
                    });
                    return true;
                }

                const htmlText = event.clipboardData?.getData('text/html') ?? '';
                if (rawPlain && isSimpleHtmlWrapper(htmlText) && looksLikeMarkdown(rawPlain)) {
                    event.preventDefault();
                    const { state } = view;
                    const { from, to } = state.selection;
                    const $from = state.doc.resolve(from);
                    const emptyPara =
                        from === to && $from.parent.type.name === 'paragraph' && $from.parent.textContent.length === 0;
                    const lines = rawPlain.split(/\r?\n/);
                    const paraType = state.schema.nodes.paragraph;

                    // Step 1: Insert raw plain text (separate undo step)
                    let replaceStart = from;
                    let replaceEnd = to;
                    const tr1 = state.tr;
                    if (lines.length > 1 && paraType) {
                        const plainNodes = lines.map((line) =>
                            paraType.create(null, line ? state.schema.text(line) : null),
                        );
                        if (emptyPara) {
                            replaceStart = $from.before($from.depth);
                            replaceEnd = $from.after($from.depth);
                        }
                        tr1.replaceWith(replaceStart, replaceEnd, plainNodes);
                    } else {
                        tr1.insertText(rawPlain, from, to);
                    }
                    const insertedFrom = tr1.mapping.maps[0].map(replaceStart, -1);
                    const insertedTo = tr1.mapping.maps[0].map(replaceEnd, 1);
                    view.dispatch(tr1);
                    view.dispatch(closeHistory(view.state.tr));

                    // Step 2: Convert inserted plain text into rich TipTap Markdown nodes
                    const parsedDoc = markdownToTipTap(rawPlain);
                    const rawNodes = Array.isArray(parsedDoc.content) ? parsedDoc.content : [];
                    const pmNodes = rawNodes
                        .map((n) => {
                            try {
                                return view.state.schema.nodeFromJSON(n);
                            } catch {
                                return null;
                            }
                        })
                        .filter((n): n is NonNullable<typeof n> => n !== null);

                    if (pmNodes.length > 0) {
                        let tr2 = view.state.tr;
                        if (
                            lines.length === 1 &&
                            !emptyPara &&
                            pmNodes.length === 1 &&
                            pmNodes[0].type.name === 'paragraph'
                        ) {
                            tr2 = tr2.replaceWith(insertedFrom, insertedTo, pmNodes[0].content);
                        } else if (lines.length === 1 && emptyPara) {
                            const $cur = view.state.doc.resolve(insertedFrom);
                            tr2 = tr2.replaceWith($cur.before($cur.depth), $cur.after($cur.depth), pmNodes);
                        } else {
                            tr2 = tr2.replaceWith(
                                insertedFrom,
                                Math.min(insertedTo, view.state.doc.content.size),
                                pmNodes,
                            );
                        }
                        tr2.scrollIntoView();
                        view.dispatch(tr2);

                        toast(tRef.current('docs.editor.smartPasteApplied'), {
                            action: {
                                label: tRef.current('docs.editor.smartPasteUndo'),
                                onClick: () => {
                                    editorRef.current?.chain().focus().undo().run();
                                },
                            },
                        });
                    }
                    return true;
                }

                return false;
            },
            handleDrop: (_view, event, _slice, moved) => {
                if (moved) return false;
                const ed = editorRef.current;
                if (!ed?.isEditable) return false;
                const files = Array.from(event.dataTransfer?.files ?? []);
                if (files.length === 0) return false;
                event.preventDefault();
                void uploadRef.current(files);
                return true;
            },
        },
    });

    editorRef.current = editor;

    useEffect(() => {
        onEditorReady?.(editor);
        return () => onEditorReady?.(null);
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [editor]);

    useEffect(() => {
        if (editor && editor.isEditable !== editable) {
            editor.setEditable(editable, false);
        }
    }, [editor, editable]);

    const state = useEditorState({
        editor,
        selector: ({ editor: ed }) => {
            if (!ed) return null;
            return {
                h1: ed.isActive('heading', { level: 1 }),
                h2: ed.isActive('heading', { level: 2 }),
                h3: ed.isActive('heading', { level: 3 }),
                bold: ed.isActive('bold'),
                italic: ed.isActive('italic'),
                strike: ed.isActive('strike'),
                code: ed.isActive('code'),
                bulletList: ed.isActive('bulletList'),
                orderedList: ed.isActive('orderedList'),
                taskList: ed.isActive('taskList'),
                blockquote: ed.isActive('blockquote'),
                codeBlock: ed.isActive('codeBlock'),
                codeLanguage: ed.isActive('codeBlock')
                    ? String(ed.getAttributes('codeBlock').language ?? '') || PLAIN_LANGUAGE
                    : PLAIN_LANGUAGE,
                table: ed.isActive('table'),
                callout: ed.isActive('callout'),
                toggle: ed.isActive('toggleBlock'),
            };
        },
    });

    const languages = useMemo(() => [PLAIN_LANGUAGE, ...lowlight.listLanguages().sort()], []);

    if (!editor) return null;

    const selectionPayload = (): DocumentEditorSelection | null => {
        const { from, to } = editor.state.selection;
        if (from === to) return null;
        const text = editor.state.doc.textBetween(from, to, '\n', ' ').trim();
        return text ? { from, to, text } : null;
    };

    const handlePick = (e: React.ChangeEvent<HTMLInputElement>) => {
        const files = Array.from(e.target.files ?? []);
        e.target.value = '';
        if (files.length > 0) void uploadFiles(files);
    };

    const chain = () => editor.chain().focus();

    return (
        <div
            className={`doc-editor ${focusMode ? 'doc-focus-mode' : ''}`}
            data-testid="document-editor"
            data-focus-mode={focusMode ? 'true' : 'false'}
        >
            {editable && state && (
                <div
                    className="sticky top-[6.75rem] z-20 -mx-1 mb-4 flex flex-wrap items-center gap-0.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)]/95 px-1.5 py-1 shadow-xs backdrop-blur-xs print:hidden"
                    data-testid="doc-editor-toolbar"
                >
                    <ToolbarButton
                        active={state.h1}
                        label={t('ui.cmdHeading1')}
                        onClick={() => chain().toggleHeading({ level: 1 }).run()}
                    >
                        <Heading1 className="h-3.5 w-3.5" />
                    </ToolbarButton>
                    <ToolbarButton
                        active={state.h2}
                        label={t('ui.cmdHeading2')}
                        onClick={() => chain().toggleHeading({ level: 2 }).run()}
                    >
                        <Heading2 className="h-3.5 w-3.5" />
                    </ToolbarButton>
                    <ToolbarButton
                        active={state.h3}
                        label={t('docs.editor.cmdHeading3')}
                        onClick={() => chain().toggleHeading({ level: 3 }).run()}
                    >
                        <Heading3 className="h-3.5 w-3.5" />
                    </ToolbarButton>
                    <Separator orientation="vertical" className="mx-0.5 h-5" />
                    <ToolbarButton
                        active={state.bold}
                        label={t('ui.toolbarBold')}
                        onClick={() => chain().toggleBold().run()}
                    >
                        <Bold className="h-3.5 w-3.5" />
                    </ToolbarButton>
                    <ToolbarButton
                        active={state.italic}
                        label={t('ui.toolbarItalic')}
                        onClick={() => chain().toggleItalic().run()}
                    >
                        <Italic className="h-3.5 w-3.5" />
                    </ToolbarButton>
                    <ToolbarButton
                        active={state.strike}
                        label={t('ui.toolbarStrike')}
                        onClick={() => chain().toggleStrike().run()}
                    >
                        <Strikethrough className="h-3.5 w-3.5" />
                    </ToolbarButton>
                    <ToolbarButton
                        active={state.code}
                        label={t('docs.editor.inlineCode')}
                        onClick={() => chain().toggleCode().run()}
                    >
                        <Code className="h-3.5 w-3.5" />
                    </ToolbarButton>
                    <Separator orientation="vertical" className="mx-0.5 h-5" />
                    <ToolbarButton
                        active={state.bulletList}
                        label={t('ui.cmdBulletList')}
                        onClick={() => chain().toggleBulletList().run()}
                    >
                        <List className="h-3.5 w-3.5" />
                    </ToolbarButton>
                    <ToolbarButton
                        active={state.orderedList}
                        label={t('ui.cmdOrderedList')}
                        onClick={() => chain().toggleOrderedList().run()}
                    >
                        <ListOrdered className="h-3.5 w-3.5" />
                    </ToolbarButton>
                    <ToolbarButton
                        active={state.taskList}
                        label={t('ui.cmdChecklist')}
                        onClick={() => chain().toggleTaskList().run()}
                    >
                        <CheckSquare className="h-3.5 w-3.5" />
                    </ToolbarButton>
                    <ToolbarButton
                        active={state.blockquote}
                        label={t('ui.cmdBlockquote')}
                        onClick={() => chain().toggleBlockquote().run()}
                    >
                        <Quote className="h-3.5 w-3.5" />
                    </ToolbarButton>
                    <Separator orientation="vertical" className="mx-0.5 h-5" />
                    <ToolbarButton
                        active={state.callout}
                        label={t('docs.editor.cmdCallout')}
                        testId="toolbar-callout"
                        onClick={() =>
                            chain()
                                .insertContent({
                                    type: 'callout',
                                    attrs: { tone: 'info', icon: CALLOUT_DEFAULT_ICONS.info },
                                    content: [{ type: 'paragraph' }],
                                })
                                .run()
                        }
                    >
                        <Lightbulb className="h-3.5 w-3.5" />
                    </ToolbarButton>
                    <ToolbarButton
                        active={state.toggle}
                        label={t('docs.editor.cmdToggle')}
                        testId="toolbar-toggle"
                        onClick={() =>
                            chain()
                                .insertContent({
                                    type: 'toggleBlock',
                                    attrs: { title: '', open: true },
                                    content: [{ type: 'paragraph' }],
                                })
                                .run()
                        }
                    >
                        <ChevronsDownUp className="h-3.5 w-3.5" />
                    </ToolbarButton>
                    <ToolbarButton
                        active={state.codeBlock}
                        label={t('ui.cmdCodeBlock')}
                        onClick={() => chain().toggleCodeBlock().run()}
                    >
                        <Code2 className="h-3.5 w-3.5" />
                    </ToolbarButton>
                    <ToolbarButton
                        active={state.table}
                        label={t('ui.cmdTable')}
                        onClick={() => chain().insertTable({ rows: 3, cols: 3, withHeaderRow: true }).run()}
                    >
                        <TableIcon className="h-3.5 w-3.5" />
                    </ToolbarButton>
                    <ToolbarButton
                        label={t('docs.editor.cmdToc')}
                        testId="toolbar-toc"
                        onClick={() => chain().insertContent({ type: 'tocBlock' }).run()}
                    >
                        <ListTree className="h-3.5 w-3.5" />
                    </ToolbarButton>
                    <ToolbarButton label={t('ui.cmdDivider')} onClick={() => chain().setHorizontalRule().run()}>
                        <Minus className="h-3.5 w-3.5" />
                    </ToolbarButton>
                    <Separator orientation="vertical" className="mx-0.5 h-5" />
                    <ToolbarButton label={t('ui.cmdUploadImage')} onClick={() => imageInputRef.current?.click()}>
                        <ImagePlus className="h-3.5 w-3.5" />
                    </ToolbarButton>
                    <ToolbarButton label={t('docs.editor.cmdFile')} onClick={() => fileInputRef.current?.click()}>
                        <Paperclip className="h-3.5 w-3.5" />
                    </ToolbarButton>
                    <ToolbarButton label={t('docs.editor.cmdPage')} onClick={() => setPagePickerOpen(true)}>
                        <FilePlus2 className="h-3.5 w-3.5" />
                    </ToolbarButton>
                    <ToolbarButton
                        label={t('docs.editor.cmdStatusBadge')}
                        testId="toolbar-status-badge"
                        onClick={() =>
                            chain()
                                .insertContent({ type: 'statusBadge', attrs: { label: 'In Progress', color: 'blue' } })
                                .run()
                        }
                    >
                        <Tag className="h-3.5 w-3.5" />
                    </ToolbarButton>
                    <ToolbarButton
                        label={t('docs.editor.cmdMathBlock')}
                        testId="toolbar-math-block"
                        onClick={() =>
                            chain()
                                .insertContent({ type: 'mathBlock', attrs: { latex: '' } })
                                .run()
                        }
                    >
                        <Sigma className="h-3.5 w-3.5" />
                    </ToolbarButton>
                    <ToolbarButton
                        label={t('docs.editor.cmdMermaid')}
                        testId="toolbar-mermaid"
                        onClick={() => chain().setCodeBlock({ language: 'mermaid' }).run()}
                    >
                        <GitBranch className="h-3.5 w-3.5" />
                    </ToolbarButton>

                    {state.codeBlock && (
                        <>
                            <Separator orientation="vertical" className="mx-0.5 h-5" />
                            <Select
                                value={state.codeLanguage}
                                onValueChange={(lang) =>
                                    chain()
                                        .updateAttributes('codeBlock', {
                                            language: lang === PLAIN_LANGUAGE ? null : lang,
                                        })
                                        .run()
                                }
                            >
                                <SelectTrigger
                                    className="h-7 w-36 text-xs"
                                    aria-label={t('docs.editor.codeLanguage')}
                                    data-testid="code-language-select"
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
                        </>
                    )}

                    {state.table && (
                        <>
                            <Separator orientation="vertical" className="mx-0.5 h-5" />
                            <ToolbarButton label={t('docs.editor.addRow')} onClick={() => chain().addRowAfter().run()}>
                                <Rows3 className="h-3.5 w-3.5" />
                            </ToolbarButton>
                            <ToolbarButton
                                label={t('docs.editor.addColumn')}
                                onClick={() => chain().addColumnAfter().run()}
                            >
                                <Columns3 className="h-3.5 w-3.5" />
                            </ToolbarButton>
                            <Button
                                type="button"
                                variant="ghost"
                                size="sm"
                                className="h-7 px-2 text-xs"
                                onClick={() => chain().deleteRow().run()}
                            >
                                {t('docs.editor.deleteRow')}
                            </Button>
                            <Button
                                type="button"
                                variant="ghost"
                                size="sm"
                                className="h-7 px-2 text-xs"
                                onClick={() => chain().deleteColumn().run()}
                            >
                                {t('docs.editor.deleteColumn')}
                            </Button>
                            <ToolbarButton
                                label={t('docs.editor.deleteTable')}
                                onClick={() => chain().deleteTable().run()}
                            >
                                <Trash2 className="h-3.5 w-3.5 text-[var(--danger-fg)]" />
                            </ToolbarButton>
                        </>
                    )}

                    <span className="ml-auto hidden pr-1 text-[10px] text-[var(--text-muted)] lg:inline">
                        {t('docs.editor.hint')}
                    </span>
                </div>
            )}

            <input ref={imageInputRef} type="file" accept="image/*" className="hidden" onChange={handlePick} />
            <input ref={fileInputRef} type="file" className="hidden" onChange={handlePick} />

            <BubbleMenu
                editor={editor}
                options={{ placement: 'top' }}
                shouldShow={({ state: s, from, to }) =>
                    from !== to &&
                    !(s.selection instanceof NodeSelection) &&
                    s.doc.textBetween(from, to, ' ').trim().length > 0 &&
                    (editable || canComment)
                }
            >
                <div
                    className="flex items-center gap-0.5 rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-1 shadow-lg"
                    data-testid="doc-bubble-menu"
                >
                    {editable && (
                        <>
                            <ToolbarButton
                                active={editor.isActive('bold')}
                                label={t('ui.toolbarBold')}
                                onClick={() => chain().toggleBold().run()}
                            >
                                <Bold className="h-3.5 w-3.5" />
                            </ToolbarButton>
                            <ToolbarButton
                                active={editor.isActive('italic')}
                                label={t('ui.toolbarItalic')}
                                onClick={() => chain().toggleItalic().run()}
                            >
                                <Italic className="h-3.5 w-3.5" />
                            </ToolbarButton>
                            <ToolbarButton
                                active={editor.isActive('strike')}
                                label={t('ui.toolbarStrike')}
                                onClick={() => chain().toggleStrike().run()}
                            >
                                <Strikethrough className="h-3.5 w-3.5" />
                            </ToolbarButton>
                            <ToolbarButton
                                active={editor.isActive('code')}
                                label={t('docs.editor.inlineCode')}
                                onClick={() => chain().toggleCode().run()}
                            >
                                <Code className="h-3.5 w-3.5" />
                            </ToolbarButton>
                            <Separator orientation="vertical" className="mx-0.5 h-5" />
                        </>
                    )}
                    {canComment && onAddComment && (
                        <Button
                            type="button"
                            variant="ghost"
                            size="sm"
                            className="h-7 gap-1 px-2 text-xs"
                            data-testid="bubble-add-comment"
                            onMouseDown={(e) => e.preventDefault()}
                            onClick={() => {
                                const sel = selectionPayload();
                                if (sel) onAddComment(sel);
                            }}
                        >
                            <MessageSquarePlus className="h-3.5 w-3.5" />
                            {t('docs.editor.addComment')}
                        </Button>
                    )}
                    {editable && canCreateIssue && onCreateIssue && (
                        <Button
                            type="button"
                            variant="ghost"
                            size="sm"
                            className="h-7 gap-1 px-2 text-xs"
                            data-testid="bubble-create-issue"
                            onMouseDown={(e) => e.preventDefault()}
                            onClick={() => {
                                const sel = selectionPayload();
                                if (sel) onCreateIssue(sel);
                            }}
                        >
                            <FilePlus2 className="h-3.5 w-3.5" />
                            {t('docs.editor.createIssue')}
                        </Button>
                    )}
                    <Button
                        type="button"
                        variant="ghost"
                        size="sm"
                        className="h-7 gap-1 px-2 text-xs"
                        data-testid="bubble-copy-markdown"
                        onMouseDown={(e) => e.preventDefault()}
                        onClick={() => {
                            const md = tipTapSliceToMarkdown(editor.state.selection.content());
                            if (!md) return;
                            void navigator.clipboard?.writeText(md).then(
                                () => toast.success(t('docs.editor.copiedAsMarkdown')),
                                () => toast.error(t('docs.editor.copyFailed')),
                            );
                        }}
                    >
                        <Copy className="h-3.5 w-3.5" />
                        {t('docs.editor.copySelectionAsMarkdown')}
                    </Button>
                </div>
            </BubbleMenu>

            <EditorContent editor={editor} />

            <Dialog open={pagePickerOpen} onOpenChange={setPagePickerOpen}>
                <DialogContent className="max-w-md overflow-hidden p-0">
                    <DialogHeader className="px-4 pt-4">
                        <DialogTitle>{t('docs.editor.linkPageTitle')}</DialogTitle>
                        <DialogDescription>{t('docs.editor.linkPageDesc')}</DialogDescription>
                    </DialogHeader>
                    <Command>
                        <CommandInput placeholder={t('docs.tree.searchPlaceholder')} />
                        <CommandList>
                            <CommandEmpty>{t('common.noResults')}</CommandEmpty>
                            <CommandGroup>
                                {pages
                                    .filter((p) => p.id !== pageId)
                                    .map((p) => (
                                        <CommandItem
                                            key={p.id}
                                            value={`${p.title} ${p.id}`}
                                            onSelect={() => {
                                                setPagePickerOpen(false);
                                                editor
                                                    .chain()
                                                    .focus()
                                                    .insertContent({
                                                        type: 'pageEmbed',
                                                        attrs: { page_id: p.id, title: p.title },
                                                    })
                                                    .run();
                                            }}
                                        >
                                            <span className="w-4 text-center">{p.icon_emoji ?? '📄'}</span>
                                            <span className="truncate">{p.title || t('docs.untitled')}</span>
                                        </CommandItem>
                                    ))}
                            </CommandGroup>
                        </CommandList>
                    </Command>
                </DialogContent>
            </Dialog>
        </div>
    );
}
