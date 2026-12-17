import { Color, TextStyle } from '@tiptap/extension-text-style';
import Highlight from '@tiptap/extension-highlight';
import Image from '@tiptap/extension-image';
import Placeholder from '@tiptap/extension-placeholder';
import Subscript from '@tiptap/extension-subscript';
import Superscript from '@tiptap/extension-superscript';
import { Table } from '@tiptap/extension-table';
import { TableCell } from '@tiptap/extension-table-cell';
import { TableHeader } from '@tiptap/extension-table-header';
import { TableRow } from '@tiptap/extension-table-row';
import TaskItem from '@tiptap/extension-task-item';
import TaskList from '@tiptap/extension-task-list';
import type { Plugin } from '@tiptap/pm/state';
import { closeHistory } from '@tiptap/pm/history';
import { NodeSelection, PluginKey } from '@tiptap/pm/state';
import { type Editor, EditorContent, Extension, useEditor, useEditorState } from '@tiptap/react';
import { BubbleMenu } from '@tiptap/react/menus';
import StarterKit from '@tiptap/starter-kit';
import Suggestion, { type SuggestionProps } from '@tiptap/suggestion';
import {
    Anchor as AnchorIcon,
    Bold,
    BookOpenCheck,
    CalendarDays,
    CheckSquare,
    ChevronsDownUp,
    Code,
    Code2,
    Columns2,
    Columns3,
    Copy,
    FilePlus2,
    GitBranch,
    Heading1,
    Heading2,
    Heading3,
    Highlighter,
    ImagePlus,
    Italic,
    Lightbulb,
    List,
    ListOrdered,
    ListTree,
    MessageSquarePlus,
    Minus,
    Palette,
    PanelTop,
    Paperclip,
    Plus,
    Quote,
    Rows3,
    Sigma,
    Strikethrough,
    Subscript as SubscriptIcon,
    Superscript as SuperscriptIcon,
    Table as TableIcon,
    TableProperties,
    Tag,
    Tags,
    Trash2,
} from 'lucide-react';
import { forwardRef, useEffect, useImperativeHandle, useMemo, useRef, useState } from 'react';
import { toast } from 'sonner';
import { IssueTypeIcon } from '@/components/icons/JiraIcons';
import { Button } from '@/components/ui/button';
import { Command, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList } from '@/components/ui/command';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Separator } from '@/components/ui/separator';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { type TranslationKey, useTranslation } from '@/i18n';
import { docsUpload } from '@/lib/docsApi';
import { looksLikeMarkdown, markdownToTipTap, normalizeDocContent, tipTapSliceToMarkdown } from '@/lib/markdownAst';
import type { IssueSearchItem, PageAssetDto, PageTreeItem, TipTapDoc } from '@/types/docs';
import { AnchorNode } from './extensions/AnchorNode';
import { EditorAiMenu, EditorVoiceButton } from './EditorAssistControls';
import { BlockDragHandleExtension } from './extensions/BlockDragHandleExtension';
import { CALLOUT_DEFAULT_ICONS, CalloutNode } from './extensions/CalloutNode';
import { CodeBlockEnhancedNode } from './extensions/CodeBlockEnhancedNode';
import { CommentHighlightMark } from './extensions/CommentHighlightMark';
import { DateInlineNode, todayIsoDate } from './extensions/DateInlineNode';
import { ContentByLabelNode, InlineTasksReportNode, PagePropertiesReportNode } from './extensions/DynamicReportNodes';
import { ExcerptIncludeNode, ExcerptNode } from './extensions/ExcerptNodes';
import { FootnoteDefinitionNode, FootnoteReferenceNode } from './extensions/FootnoteNodes';
import { ContainerPageLinkPreview } from '@/components/docs/PageLinkPreviewPopover';
import { InlineDatabaseNode } from './extensions/InlineDatabaseNode';
import { IssueEmbedNode } from './extensions/IssueEmbedNode';
import { JqlIssuesBlockNode } from './extensions/JqlIssuesBlockNode';
import { LayoutColumnNode, LayoutColumnsNode } from './extensions/LayoutColumnsNode';
import { MarkdownClipboardPlugin } from './extensions/MarkdownClipboardPlugin';
import { MarkdownInputRules } from './extensions/MarkdownInputRules';
import { MathBlockNode, MathInlineNode } from './extensions/MathNodes';
import { MediaEmbedNode } from './extensions/MediaEmbedNode';
import { MermaidBlockNode } from './extensions/MermaidBlockNode';
import { OpenApiBlockNode } from './extensions/OpenApiBlockNode';
import { PageEmbedNode } from './extensions/PageEmbedNode';
import { StatusBadgeNode } from './extensions/StatusBadgeNode';
import {
    type EditorCollabMode,
    SuggestingModeExtension,
    SuggestionDeleteMark,
    SuggestionInsertMark,
} from './extensions/SuggestionMarks';
import { SyncedBlockNode } from './extensions/SyncedBlockNode';
import { TabPanelNode, TabsBlockNode } from './extensions/TabsBlockNode';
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

const TEXT_COLOR_SWATCHES = ['#172B4D', '#44546F', '#0C66E4', '#1F845A', '#A54800', '#AE2E24', '#6E5DC6'];
const HIGHLIGHT_COLOR_SWATCHES = ['#FFF0B3', '#DEEBFF', '#E3FCEF', '#FFEBE6', '#EAE6FF', '#F1F2F4'];

function nextFootnoteId(editor: Editor): string {
    const used = new Set<string>();
    editor.state.doc.descendants((node) => {
        if (node.type.name === 'footnoteReference' || node.type.name === 'footnoteDefinition') {
            const id = String(node.attrs?.id ?? '');
            if (id) used.add(id);
        }
        return true;
    });
    let n = 1;
    while (used.has(String(n))) n++;
    return String(n);
}

function insertFootnotePair(editor: Editor, range?: { from: number; to: number }) {
    const fnId = nextFootnoteId(editor);
    const chain = editor.chain().focus();
    if (range) chain.deleteRange(range);
    chain.insertContent([{ type: 'footnoteReference', attrs: { id: fnId } }]).run();

    const endPos = editor.state.doc.content.size;
    editor
        .chain()
        .insertContentAt(endPos, {
            type: 'footnoteDefinition',
            attrs: { id: fnId },
            content: [{ type: 'paragraph' }],
        })
        .run();
}

function ColorPickerPopover({
    activeColor,
    swatches,
    label,
    resetLabel,
    icon,
    onSelect,
    onReset,
    testId,
}: {
    activeColor: string | null;
    swatches: string[];
    label: string;
    resetLabel: string;
    icon: React.ReactNode;
    onSelect: (color: string) => void;
    onReset: () => void;
    testId?: string;
}) {
    const [open, setOpen] = useState(false);
    return (
        <Popover open={open} onOpenChange={setOpen}>
            <Tooltip>
                <TooltipTrigger asChild>
                    <PopoverTrigger asChild>
                        <Button
                            type="button"
                            variant="ghost"
                            size="icon"
                            aria-label={label}
                            data-testid={testId}
                            onMouseDown={(e) => e.preventDefault()}
                            className={`relative h-7 w-7 ${activeColor ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]' : 'text-[var(--text-secondary)]'}`}
                        >
                            {icon}
                            {activeColor && (
                                <span
                                    className="absolute bottom-0.5 left-1.5 right-1.5 h-0.5 rounded-full"
                                    style={{ backgroundColor: activeColor }}
                                />
                            )}
                        </Button>
                    </PopoverTrigger>
                </TooltipTrigger>
                <TooltipContent>{label}</TooltipContent>
            </Tooltip>
            <PopoverContent align="start" className="w-48 space-y-2 p-2.5" onOpenAutoFocus={(e) => e.preventDefault()}>
                <p className="text-[11px] font-semibold text-[var(--text-secondary)]">{label}</p>
                <div className="flex flex-wrap gap-1.5">
                    {swatches.map((color) => (
                        <button
                            key={color}
                            type="button"
                            aria-label={color}
                            onMouseDown={(e) => e.preventDefault()}
                            onClick={() => {
                                onSelect(color);
                                setOpen(false);
                            }}
                            className={`h-5 w-5 cursor-pointer rounded border transition-transform hover:scale-110 ${
                                activeColor?.toLowerCase() === color.toLowerCase()
                                    ? 'border-[var(--focus-ring)] ring-2 ring-[var(--focus-ring)]'
                                    : 'border-[var(--border-default)]'
                            }`}
                            style={{ backgroundColor: color }}
                        />
                    ))}
                </div>
                <Button
                    type="button"
                    variant="ghost"
                    size="sm"
                    className="h-6 w-full text-[11px]"
                    onMouseDown={(e) => e.preventDefault()}
                    onClick={() => {
                        onReset();
                        setOpen(false);
                    }}
                >
                    {resetLabel}
                </Button>
            </PopoverContent>
        </Popover>
    );
}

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
    editorMode = 'editing',
    aiEnabled = false,
    spaceId,
    pageTitle,
    currentUser = null,
    collabPlugins = null,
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
    editorMode?: EditorCollabMode;
    aiEnabled?: boolean;
    spaceId?: number;
    pageTitle?: string;
    currentUser?: { id: number; name: string } | null;
    collabPlugins?: Plugin[] | null;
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
    const editorContainerRef = useRef<HTMLDivElement>(null);
    const editorRef = useRef<Editor | null>(null);
    const editorModeRef = useRef<EditorCollabMode>(editorMode);
    editorModeRef.current = editorMode;
    const actorRef = useRef<{ id: number; name: string }>(currentUser ?? { id: 0, name: 'Member' });
    actorRef.current = currentUser ?? { id: 0, name: 'Member' };
    const collabEnabled = Boolean(collabPlugins && collabPlugins.length > 0);
    const collabEnabledRef = useRef(collabEnabled);
    collabEnabledRef.current = collabEnabled;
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
                    editor
                        .chain()
                        .focus()
                        .deleteRange(range)
                        .insertContent({ type: 'mermaidBlock', attrs: { code: '', view_mode: 'split' } })
                        .run(),
            },
            {
                id: 'columns2',
                titleKey: 'docs.editor.cmdColumns2',
                descriptionKey: 'docs.editor.cmdColumns2Desc',
                command: (editor, range) =>
                    editor
                        .chain()
                        .focus()
                        .deleteRange(range)
                        .insertContent({
                            type: 'layoutColumns',
                            attrs: { columns: 2 },
                            content: [
                                { type: 'layoutColumn', content: [{ type: 'paragraph' }] },
                                { type: 'layoutColumn', content: [{ type: 'paragraph' }] },
                            ],
                        })
                        .run(),
            },
            {
                id: 'columns3',
                titleKey: 'docs.editor.cmdColumns3',
                descriptionKey: 'docs.editor.cmdColumns3Desc',
                command: (editor, range) =>
                    editor
                        .chain()
                        .focus()
                        .deleteRange(range)
                        .insertContent({
                            type: 'layoutColumns',
                            attrs: { columns: 3 },
                            content: [
                                { type: 'layoutColumn', content: [{ type: 'paragraph' }] },
                                { type: 'layoutColumn', content: [{ type: 'paragraph' }] },
                                { type: 'layoutColumn', content: [{ type: 'paragraph' }] },
                            ],
                        })
                        .run(),
            },
            {
                id: 'tabs',
                titleKey: 'docs.editor.cmdTabs',
                descriptionKey: 'docs.editor.cmdTabsDesc',
                command: (editor, range) =>
                    editor
                        .chain()
                        .focus()
                        .deleteRange(range)
                        .insertContent({
                            type: 'tabsBlock',
                            attrs: { active_tab: 0 },
                            content: [
                                { type: 'tabPanel', attrs: { title: 'Tab 1' }, content: [{ type: 'paragraph' }] },
                                { type: 'tabPanel', attrs: { title: 'Tab 2' }, content: [{ type: 'paragraph' }] },
                            ],
                        })
                        .run(),
            },
            {
                id: 'date',
                titleKey: 'docs.editor.cmdDate',
                descriptionKey: 'docs.editor.cmdDateDesc',
                command: (editor, range) =>
                    editor
                        .chain()
                        .focus()
                        .deleteRange(range)
                        .insertContent([
                            { type: 'dateInline', attrs: { date: todayIsoDate() } },
                            { type: 'text', text: ' ' },
                        ])
                        .run(),
            },
            {
                id: 'anchor',
                titleKey: 'docs.editor.cmdAnchor',
                descriptionKey: 'docs.editor.cmdAnchorDesc',
                command: (editor, range) =>
                    editor
                        .chain()
                        .focus()
                        .deleteRange(range)
                        .insertContent([
                            { type: 'anchor', attrs: { id: 'section' } },
                            { type: 'text', text: ' ' },
                        ])
                        .run(),
            },
            {
                id: 'excerpt',
                titleKey: 'docs.editor.cmdExcerpt',
                descriptionKey: 'docs.editor.cmdExcerptDesc',
                command: (editor, range) =>
                    editor
                        .chain()
                        .focus()
                        .deleteRange(range)
                        .insertContent({
                            type: 'excerpt',
                            attrs: { name: null, hidden: false },
                            content: [{ type: 'paragraph' }],
                        })
                        .run(),
            },
            {
                id: 'excerptInclude',
                titleKey: 'docs.editor.cmdExcerptInclude',
                descriptionKey: 'docs.editor.cmdExcerptIncludeDesc',
                command: (editor, range) =>
                    editor
                        .chain()
                        .focus()
                        .deleteRange(range)
                        .insertContent({
                            type: 'excerptInclude',
                            attrs: { page_id: null, excerpt_name: null, show_panel: true },
                        })
                        .run(),
            },
            {
                id: 'contentByLabel',
                titleKey: 'docs.editor.cmdContentByLabel',
                descriptionKey: 'docs.editor.cmdContentByLabelDesc',
                command: (editor, range) =>
                    editor
                        .chain()
                        .focus()
                        .deleteRange(range)
                        .insertContent({
                            type: 'contentByLabel',
                            attrs: { labels: [], scope: 'space', limit: 20, show_excerpt: false },
                        })
                        .run(),
            },
            {
                id: 'pagePropertiesReport',
                titleKey: 'docs.editor.cmdPagePropertiesReport',
                descriptionKey: 'docs.editor.cmdPagePropertiesReportDesc',
                command: (editor, range) =>
                    editor
                        .chain()
                        .focus()
                        .deleteRange(range)
                        .insertContent({
                            type: 'pagePropertiesReport',
                            attrs: { labels: [], columns: [], limit: 20 },
                        })
                        .run(),
            },
            {
                id: 'inlineTasksReport',
                titleKey: 'docs.editor.cmdInlineTasksReport',
                descriptionKey: 'docs.editor.cmdInlineTasksReportDesc',
                command: (editor, range) =>
                    editor
                        .chain()
                        .focus()
                        .deleteRange(range)
                        .insertContent({
                            type: 'inlineTasksReport',
                            attrs: { scope: 'space', status: 'pending', limit: 50 },
                        })
                        .run(),
            },
            {
                id: 'footnote',
                titleKey: 'docs.editor.footnoteLabel',
                descriptionKey: 'docs.editor.footnotePlaceholder',
                command: (editor, range) => insertFootnotePair(editor, range),
            },
            {
                id: 'jqlIssues',
                titleKey: 'docs.editor.cmdJqlIssues',
                descriptionKey: 'docs.editor.cmdJqlIssuesDesc',
                command: (editor, range) =>
                    editor
                        .chain()
                        .focus()
                        .deleteRange(range)
                        .insertContent({
                            type: 'jqlIssuesBlock',
                            attrs: { jql: '', view_mode: 'table', limit: 20 },
                        })
                        .run(),
            },
            {
                id: 'inlineDatabase',
                titleKey: 'docs.editor.cmdInlineDatabase',
                descriptionKey: 'docs.editor.cmdInlineDatabaseDesc',
                command: (editor, range) =>
                    editor
                        .chain()
                        .focus()
                        .deleteRange(range)
                        .insertContent({
                            type: 'inlineDatabase',
                            attrs: { database_id: null, view_id: null },
                        })
                        .run(),
            },
            {
                id: 'syncedBlock',
                titleKey: 'docs.editor.cmdSyncedBlock',
                descriptionKey: 'docs.editor.cmdSyncedBlockDesc',
                command: (editor, range) => {
                    const syncGroupId =
                        typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function'
                            ? `sb-${crypto.randomUUID().slice(0, 12)}`
                            : `sb-${Date.now().toString(36)}`;
                    editor
                        .chain()
                        .focus()
                        .deleteRange(range)
                        .insertContent({
                            type: 'syncedBlock',
                            attrs: { sync_group_id: syncGroupId },
                            content: [{ type: 'paragraph' }],
                        })
                        .run();
                },
            },
            {
                id: 'openApi',
                titleKey: 'docs.editor.cmdOpenApi',
                descriptionKey: 'docs.editor.cmdOpenApiDesc',
                command: (editor, range) =>
                    editor
                        .chain()
                        .focus()
                        .deleteRange(range)
                        .insertContent({
                            type: 'openApiBlock',
                            attrs: { source_type: 'inline', spec_text: '' },
                        })
                        .run(),
            },
        ];
    }, []);
    const slashItemsRef = useRef(slashItems);
    slashItemsRef.current = slashItems;

    const collabExtension = useMemo(() => {
        if (!collabPlugins || collabPlugins.length === 0) return null;
        return Extension.create({
            name: 'docYjsCollab',
            addProseMirrorPlugins() {
                return collabPlugins;
            },
        });
    }, [collabPlugins]);

    const editor = useEditor(
        {
            editable,
            extensions: [
                StarterKit.configure({
                    codeBlock: false,
                    undoRedo: collabEnabled ? false : undefined,
                    link: { openOnClick: !editable, autolink: true },
                }),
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
                CodeBlockEnhancedNode.configure({ lowlight }),
                MermaidBlockNode,
                LayoutColumnsNode,
                LayoutColumnNode,
                TabsBlockNode,
                TabPanelNode,
                SmartLinkNode,
                CalloutNode,
                ToggleBlockNode,
                TocBlockNode,
                IssueEmbedNode,
                PageEmbedNode,
                MediaEmbedNode,
                StatusBadgeNode,
                DateInlineNode,
                AnchorNode,
                ExcerptNode,
                ExcerptIncludeNode,
                ContentByLabelNode,
                PagePropertiesReportNode,
                InlineTasksReportNode,
                MathInlineNode,
                MathBlockNode,
                FootnoteReferenceNode,
                FootnoteDefinitionNode,
                TextStyle,
                Color,
                Highlight.configure({ multicolor: true }),
                Subscript,
                Superscript,
                CommentHighlightMark,
                SuggestionInsertMark,
                SuggestionDeleteMark,
                SuggestingModeExtension.configure({
                    isSuggesting: () => editorModeRef.current === 'suggesting',
                    getActor: () => actorRef.current,
                }),
                JqlIssuesBlockNode,
                InlineDatabaseNode,
                SyncedBlockNode,
                OpenApiBlockNode,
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
                ...(collabExtension ? [collabExtension] : []),
            ],
            content: collabEnabled ? undefined : normalizeDocContent(initialContent),
            onUpdate: ({ editor: ed }) => {
                callbacks.current.onChange(ed.getJSON() as TipTapDoc);
            },
            editorProps: {
                attributes: {
                    class: 'tiptap-prose doc-prose focus:outline-none min-h-[50vh] pb-32',
                    'data-testid': 'doc-editor-content',
                },
                handleKeyDown: (_view, event) => {
                    if ((event.metaKey || event.ctrlKey) && event.shiftKey && event.key?.toLowerCase() === 'v') {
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
                            from === to &&
                            $from.parent.type.name === 'paragraph' &&
                            $from.parent.textContent.length === 0;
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
                        if (!collabEnabledRef.current) {
                            view.dispatch(closeHistory(view.state.tr));
                        }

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
        },
        [collabExtension],
    );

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
                subscript: ed.isActive('subscript'),
                superscript: ed.isActive('superscript'),
                textColor: (ed.getAttributes('textStyle').color as string | undefined) ?? null,
                highlightColor: ed.isActive('highlight')
                    ? ((ed.getAttributes('highlight').color as string | undefined) ?? '#FFF0B3')
                    : null,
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
            ref={editorContainerRef}
            className={`doc-editor ${focusMode ? 'doc-focus-mode' : ''}`}
            data-testid="document-editor"
            data-focus-mode={focusMode ? 'true' : 'false'}
        >
            {editable && state && (
                <div
                    className="sticky top-[6.75rem] z-20 -mx-1 mb-4 flex flex-wrap items-center gap-0.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)]/95 px-1.5 py-1 shadow-xs backdrop-blur-xs print:hidden"
                    data-testid="doc-editor-toolbar"
                >
                    <EditorAiMenu editor={editor} aiEnabled={aiEnabled} spaceId={spaceId} contextTitle={pageTitle} />
                    <EditorVoiceButton editor={editor} />
                    <span aria-hidden="true" className="mx-0.5 h-4 w-px bg-[var(--border-default)]" />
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
                    <ToolbarButton
                        active={state.subscript}
                        label={t('docs.editor.subscript')}
                        testId="toolbar-subscript"
                        onClick={() => chain().toggleSubscript().run()}
                    >
                        <SubscriptIcon className="h-3.5 w-3.5" />
                    </ToolbarButton>
                    <ToolbarButton
                        active={state.superscript}
                        label={t('docs.editor.superscript')}
                        testId="toolbar-superscript"
                        onClick={() => chain().toggleSuperscript().run()}
                    >
                        <SuperscriptIcon className="h-3.5 w-3.5" />
                    </ToolbarButton>
                    <ColorPickerPopover
                        activeColor={state.textColor}
                        swatches={TEXT_COLOR_SWATCHES}
                        label={t('docs.editor.textColor')}
                        resetLabel={t('docs.editor.clearColor')}
                        icon={<Palette className="h-3.5 w-3.5" />}
                        onSelect={(color) => chain().setColor(color).run()}
                        onReset={() => chain().unsetColor().run()}
                        testId="toolbar-text-color"
                    />
                    <ColorPickerPopover
                        activeColor={state.highlightColor}
                        swatches={HIGHLIGHT_COLOR_SWATCHES}
                        label={t('docs.editor.highlightColor')}
                        resetLabel={t('docs.editor.clearColor')}
                        icon={<Highlighter className="h-3.5 w-3.5" />}
                        onSelect={(color) => chain().setHighlight({ color }).run()}
                        onReset={() => chain().unsetHighlight().run()}
                        testId="toolbar-highlight-color"
                    />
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
                        onClick={() =>
                            chain()
                                .insertContent({ type: 'mermaidBlock', attrs: { code: '', view_mode: 'split' } })
                                .run()
                        }
                    >
                        <GitBranch className="h-3.5 w-3.5" />
                    </ToolbarButton>
                    <DropdownMenu>
                        <Tooltip>
                            <TooltipTrigger asChild>
                                <DropdownMenuTrigger asChild>
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        size="icon"
                                        aria-label={t('docs.editor.blockMenu.addBlockBelow')}
                                        data-testid="toolbar-insert-macro"
                                        onMouseDown={(e) => e.preventDefault()}
                                        className="h-7 w-7 text-[var(--text-secondary)]"
                                    >
                                        <Plus className="h-3.5 w-3.5" />
                                    </Button>
                                </DropdownMenuTrigger>
                            </TooltipTrigger>
                            <TooltipContent>{t('docs.editor.blockMenu.addBlockBelow')}</TooltipContent>
                        </Tooltip>
                        <DropdownMenuContent align="start" className="w-56">
                            <DropdownMenuItem
                                onSelect={() =>
                                    chain()
                                        .insertContent({
                                            type: 'layoutColumns',
                                            attrs: { columns: 2 },
                                            content: [
                                                { type: 'layoutColumn', content: [{ type: 'paragraph' }] },
                                                { type: 'layoutColumn', content: [{ type: 'paragraph' }] },
                                            ],
                                        })
                                        .run()
                                }
                            >
                                <Columns2 className="h-3.5 w-3.5" />
                                {t('docs.editor.cmdColumns2')}
                            </DropdownMenuItem>
                            <DropdownMenuItem
                                onSelect={() =>
                                    chain()
                                        .insertContent({
                                            type: 'layoutColumns',
                                            attrs: { columns: 3 },
                                            content: [
                                                { type: 'layoutColumn', content: [{ type: 'paragraph' }] },
                                                { type: 'layoutColumn', content: [{ type: 'paragraph' }] },
                                                { type: 'layoutColumn', content: [{ type: 'paragraph' }] },
                                            ],
                                        })
                                        .run()
                                }
                            >
                                <Columns3 className="h-3.5 w-3.5" />
                                {t('docs.editor.cmdColumns3')}
                            </DropdownMenuItem>
                            <DropdownMenuItem
                                onSelect={() =>
                                    chain()
                                        .insertContent({
                                            type: 'tabsBlock',
                                            attrs: { active_tab: 0 },
                                            content: [
                                                {
                                                    type: 'tabPanel',
                                                    attrs: { title: 'Tab 1' },
                                                    content: [{ type: 'paragraph' }],
                                                },
                                                {
                                                    type: 'tabPanel',
                                                    attrs: { title: 'Tab 2' },
                                                    content: [{ type: 'paragraph' }],
                                                },
                                            ],
                                        })
                                        .run()
                                }
                            >
                                <PanelTop className="h-3.5 w-3.5" />
                                {t('docs.editor.cmdTabs')}
                            </DropdownMenuItem>
                            <DropdownMenuSeparator />
                            <DropdownMenuItem
                                onSelect={() =>
                                    chain()
                                        .insertContent([
                                            { type: 'dateInline', attrs: { date: todayIsoDate() } },
                                            { type: 'text', text: ' ' },
                                        ])
                                        .run()
                                }
                            >
                                <CalendarDays className="h-3.5 w-3.5" />
                                {t('docs.editor.cmdDate')}
                            </DropdownMenuItem>
                            <DropdownMenuItem
                                onSelect={() =>
                                    chain()
                                        .insertContent([
                                            { type: 'anchor', attrs: { id: 'section' } },
                                            { type: 'text', text: ' ' },
                                        ])
                                        .run()
                                }
                            >
                                <AnchorIcon className="h-3.5 w-3.5" />
                                {t('docs.editor.cmdAnchor')}
                            </DropdownMenuItem>
                            <DropdownMenuItem onSelect={() => insertFootnotePair(editor)}>
                                <BookOpenCheck className="h-3.5 w-3.5" />
                                {t('docs.editor.footnoteLabel')}
                            </DropdownMenuItem>
                            <DropdownMenuSeparator />
                            <DropdownMenuItem
                                onSelect={() =>
                                    chain()
                                        .insertContent({
                                            type: 'excerpt',
                                            attrs: { name: null, hidden: false },
                                            content: [{ type: 'paragraph' }],
                                        })
                                        .run()
                                }
                            >
                                <BookOpenCheck className="h-3.5 w-3.5" />
                                {t('docs.editor.cmdExcerpt')}
                            </DropdownMenuItem>
                            <DropdownMenuItem
                                onSelect={() =>
                                    chain()
                                        .insertContent({
                                            type: 'excerptInclude',
                                            attrs: { page_id: null, excerpt_name: null, show_panel: true },
                                        })
                                        .run()
                                }
                            >
                                <FilePlus2 className="h-3.5 w-3.5" />
                                {t('docs.editor.cmdExcerptInclude')}
                            </DropdownMenuItem>
                            <DropdownMenuItem
                                onSelect={() =>
                                    chain()
                                        .insertContent({
                                            type: 'contentByLabel',
                                            attrs: { labels: [], scope: 'space', limit: 20, show_excerpt: false },
                                        })
                                        .run()
                                }
                            >
                                <Tags className="h-3.5 w-3.5" />
                                {t('docs.editor.cmdContentByLabel')}
                            </DropdownMenuItem>
                            <DropdownMenuItem
                                onSelect={() =>
                                    chain()
                                        .insertContent({
                                            type: 'pagePropertiesReport',
                                            attrs: { labels: [], columns: [], limit: 20 },
                                        })
                                        .run()
                                }
                            >
                                <TableProperties className="h-3.5 w-3.5" />
                                {t('docs.editor.cmdPagePropertiesReport')}
                            </DropdownMenuItem>
                            <DropdownMenuItem
                                onSelect={() =>
                                    chain()
                                        .insertContent({
                                            type: 'inlineTasksReport',
                                            attrs: { scope: 'space', status: 'pending', limit: 50 },
                                        })
                                        .run()
                                }
                            >
                                <CheckSquare className="h-3.5 w-3.5" />
                                {t('docs.editor.cmdInlineTasksReport')}
                            </DropdownMenuItem>
                        </DropdownMenuContent>
                    </DropdownMenu>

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
                            <ToolbarButton
                                active={editor.isActive('subscript')}
                                label={t('docs.editor.subscript')}
                                onClick={() => chain().toggleSubscript().run()}
                            >
                                <SubscriptIcon className="h-3.5 w-3.5" />
                            </ToolbarButton>
                            <ToolbarButton
                                active={editor.isActive('superscript')}
                                label={t('docs.editor.superscript')}
                                onClick={() => chain().toggleSuperscript().run()}
                            >
                                <SuperscriptIcon className="h-3.5 w-3.5" />
                            </ToolbarButton>
                            <ColorPickerPopover
                                activeColor={(editor.getAttributes('textStyle').color as string | undefined) ?? null}
                                swatches={TEXT_COLOR_SWATCHES}
                                label={t('docs.editor.textColor')}
                                resetLabel={t('docs.editor.clearColor')}
                                icon={<Palette className="h-3.5 w-3.5" />}
                                onSelect={(color) => chain().setColor(color).run()}
                                onReset={() => chain().unsetColor().run()}
                            />
                            <ColorPickerPopover
                                activeColor={
                                    editor.isActive('highlight')
                                        ? ((editor.getAttributes('highlight').color as string | undefined) ?? '#FFF0B3')
                                        : null
                                }
                                swatches={HIGHLIGHT_COLOR_SWATCHES}
                                label={t('docs.editor.highlightColor')}
                                resetLabel={t('docs.editor.clearColor')}
                                icon={<Highlighter className="h-3.5 w-3.5" />}
                                onSelect={(color) => chain().setHighlight({ color }).run()}
                                onReset={() => chain().unsetHighlight().run()}
                            />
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
            <ContainerPageLinkPreview containerRef={editorContainerRef} />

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
