import type { Node as PmNode } from '@tiptap/pm/model';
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
import { type Editor, EditorContent, Extension, useEditor, useEditorState, type UseEditorOptions } from '@tiptap/react';
import { BubbleMenu, type BubbleMenuProps } from '@tiptap/react/menus';
import StarterKit from '@tiptap/starter-kit';
import Suggestion, { type SuggestionProps } from '@tiptap/suggestion';
import { redo as yRedo, undo as yUndo, yUndoPluginKey } from 'y-prosemirror';
import {
    Bold,
    CheckSquare,
    ChevronDown,
    Code,
    Columns3,
    Copy,
    FilePlus2,
    Highlighter,
    ImagePlus,
    History,
    IndentDecrease,
    IndentIncrease,
    Italic,
    Link2,
    List,
    ListOrdered,
    MessageSquarePlus,
    Palette,
    Pin,
    PinOff,
    Quote,
    Redo2,
    RemoveFormatting,
    Rows3,
    Strikethrough,
    Table as TableIcon,
    Subscript as SubscriptIcon,
    Superscript as SuperscriptIcon,
    Trash2,
    Underline,
    Undo2,
    Unlink,
    MoreHorizontal,
} from 'lucide-react';
import { forwardRef, useCallback, useEffect, useImperativeHandle, useMemo, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { toast } from 'sonner';
import { caretAfterReplace } from '@/components/editor/collab/caretAfterReplace';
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
import { Input } from '@/components/ui/input';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Separator } from '@/components/ui/separator';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { useTranslation } from '@/i18n';
import { docsUpload } from '@/lib/docsApi';
import { drawioTitleFromFilename, isDrawioFilename, readDrawioFile } from '@/lib/drawio';
import { looksLikeMarkdown, markdownToTipTap, normalizeDocContent, tipTapSliceToMarkdown } from '@/lib/markdownAst';
import type { IssueSearchItem, PageAssetDto, PageTreeItem, TipTapDoc } from '@/types/docs';
import { EditableContext } from './extensions/DocEditorContext';
import { AnchorNode } from './extensions/AnchorNode';
import { EditorAiMenu, EditorVoiceButton } from './EditorAssistControls';
import { BlockDragHandleExtension } from './extensions/BlockDragHandleExtension';
import { CalloutNode } from './extensions/CalloutNode';
import { CodeBlockEnhancedNode } from './extensions/CodeBlockEnhancedNode';
import { CommentHighlightMark } from './extensions/CommentHighlightMark';
import { DateInlineNode } from './extensions/DateInlineNode';
import { ContentByLabelNode, InlineTasksReportNode, PagePropertiesReportNode } from './extensions/DynamicReportNodes';
import { ExcerptIncludeNode, ExcerptNode } from './extensions/ExcerptNodes';
import { FootnoteDefinitionNode, FootnoteReferenceNode } from './extensions/FootnoteNodes';
import { ContainerPageLinkPreview } from '@/components/docs/PageLinkPreviewPopover';
import { blockCommands } from './blockCatalog';
import { useKeyboardInset } from './useKeyboardInset';
import { EditorInsertMenu } from './EditorInsertMenu';
import { InlineDatabaseNode } from './extensions/InlineDatabaseNode';
import { IssueEmbedNode } from './extensions/IssueEmbedNode';
import { CqlIssuesBlockNode } from './extensions/CqlIssuesBlockNode';
import { LayoutColumnNode, LayoutColumnsNode } from './extensions/LayoutColumnsNode';
import { MarkdownClipboardPlugin } from './extensions/MarkdownClipboardPlugin';
import { MarkdownInputRules } from './extensions/MarkdownInputRules';
import { MathBlockNode, MathInlineNode } from './extensions/MathNodes';
import { MediaEmbedNode } from './extensions/MediaEmbedNode';
import { DrawioBlockNode } from './extensions/DrawioBlockNode';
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
    SlashCommandExtension,
    type SlashItem,
    SmartLinkNode,
} from './TipTapEditor';
import { DocPageIcon } from '@/components/icons/DocsIcons';

const MAX_ASSET_BYTES = 16 * 1024 * 1024;
const PLAIN_LANGUAGE = 'plaintext';
const BUBBLE_MENU_OPTIONS = { placement: 'top' } as const;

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

function ShortcutBadge({ keys }: { keys: string }) {
    return (
        <kbd className="ml-auto rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 font-mono text-[10px] font-normal text-[var(--text-muted)]">
            {keys}
        </kbd>
    );
}

function TableSizePopover({ label, onSelect }: { label: string; onSelect: (rows: number, cols: number) => void }) {
    const [open, setOpen] = useState(false);
    const [hover, setHover] = useState<{ rows: number; cols: number }>({ rows: 3, cols: 3 });
    const rowsList = [1, 2, 3, 4, 5];
    const colsList = [1, 2, 3, 4, 5, 6];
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
                            data-testid="toolbar-table-size"
                            onMouseDown={(e) => e.preventDefault()}
                            className="h-7 w-5 px-0 text-[var(--text-secondary)]"
                        >
                            <ChevronDown className="h-3 w-3" />
                        </Button>
                    </PopoverTrigger>
                </TooltipTrigger>
                <TooltipContent>{label}</TooltipContent>
            </Tooltip>
            <PopoverContent align="start" className="w-auto p-2.5">
                <div className="mb-1.5 text-center text-[11px] font-medium text-[var(--text-secondary)] tabular-nums">
                    {hover.rows} × {hover.cols}
                </div>
                <div className="grid grid-cols-6 gap-1">
                    {rowsList.map((r) =>
                        colsList.map((c) => {
                            const active = r <= hover.rows && c <= hover.cols;
                            return (
                                <button
                                    key={`${r}-${c}`}
                                    type="button"
                                    aria-label={`${r} × ${c}`}
                                    onMouseEnter={() => setHover({ rows: r, cols: c })}
                                    onClick={() => {
                                        onSelect(r, c);
                                        setOpen(false);
                                    }}
                                    className={`h-4 w-4 cursor-pointer rounded-[2px] border transition-colors ${
                                        active
                                            ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)]'
                                            : 'border-[var(--border-default)] bg-[var(--bg-canvas)] hover:border-[var(--accent-primary)]'
                                    }`}
                                />
                            );
                        }),
                    )}
                </div>
            </PopoverContent>
        </Popover>
    );
}

function LinkPopover({
    active,
    href,
    label,
    placeholder,
    applyLabel,
    removeLabel,
    onApply,
    onRemove,
}: {
    active: boolean;
    href: string;
    label: string;
    placeholder: string;
    applyLabel: string;
    removeLabel: string;
    onApply: (url: string) => void;
    onRemove: () => void;
}) {
    const [open, setOpen] = useState(false);
    const [value, setValue] = useState(href);
    useEffect(() => {
        if (open) setValue(href);
    }, [open, href]);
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
                            aria-pressed={active}
                            data-testid="toolbar-link"
                            onMouseDown={(e) => e.preventDefault()}
                            className={`h-7 w-7 ${active ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]' : 'text-[var(--text-secondary)]'}`}
                        >
                            <Link2 className="h-3.5 w-3.5" />
                        </Button>
                    </PopoverTrigger>
                </TooltipTrigger>
                <TooltipContent>{label}</TooltipContent>
            </Tooltip>
            <PopoverContent align="start" className="w-72 p-2.5">
                <form
                    onSubmit={(e) => {
                        e.preventDefault();
                        const trimmed = value.trim();
                        if (!trimmed) {
                            onRemove();
                        } else {
                            onApply(trimmed);
                        }
                        setOpen(false);
                    }}
                    className="space-y-2"
                >
                    <Input
                        value={value}
                        onChange={(e) => setValue(e.target.value)}
                        placeholder={placeholder}
                        aria-label={label}
                        className="h-8 text-xs"
                        autoFocus
                    />
                    <div className="flex items-center justify-between gap-2">
                        {active ? (
                            <Button
                                type="button"
                                variant="ghost"
                                size="sm"
                                className="h-7 gap-1 px-2 text-xs text-[var(--danger-fg)]"
                                onClick={() => {
                                    onRemove();
                                    setOpen(false);
                                }}
                            >
                                <Unlink className="h-3 w-3" />
                                {removeLabel}
                            </Button>
                        ) : (
                            <span />
                        )}
                        <Button type="submit" size="sm" className="h-7 px-2.5 text-xs">
                            {applyLabel}
                        </Button>
                    </div>
                </form>
            </PopoverContent>
        </Popover>
    );
}

// On a phone the formatting bar sits above the keyboard, where thumbs are, as one scrolling row.
const PHONE_TOOLBAR =
    'max-sm:fixed max-sm:inset-x-0 max-sm:top-auto max-sm:bottom-0 max-sm:z-30 max-sm:m-0 max-sm:flex-nowrap max-sm:overflow-x-auto max-sm:rounded-none max-sm:border-0 max-sm:border-t max-sm:px-1 max-sm:[&>*]:shrink-0 max-sm:[&_button]:h-11 max-sm:[&_button]:min-w-11';

function ToolbarButton({
    active = false,
    disabled = false,
    label,
    onClick,
    children,
    testId,
}: {
    active?: boolean;
    disabled?: boolean;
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
                    disabled={disabled}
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
    toolbarContainer,
    toolbarPinned = true,
    onToggleToolbarPin,
    onOpenHistory,
    emptyState,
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
    toolbarContainer?: HTMLElement | null;
    toolbarPinned?: boolean;
    onToggleToolbarPin?: () => void;
    onOpenHistory?: () => void;
    /** Shown under the document while it is editable and still empty. */
    emptyState?: (editor: Editor) => React.ReactNode;
    onChange: (editor: Editor) => void;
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
            const diagram = isDrawioFilename(file.name) ? await readDrawioFile(file) : null;
            if (diagram && 'xml' in diagram) {
                editorRef.current
                    ?.chain()
                    .focus()
                    .insertContent({
                        type: 'drawioBlock',
                        attrs: { title: drawioTitleFromFilename(file.name), xml: diagram.xml },
                    })
                    .run();
                continue;
            }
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

    const blocks = useMemo(
        () =>
            blockCommands({
                pickImage: () => imageInputRef.current?.click(),
                pickFile: () => fileInputRef.current?.click(),
                pickPage: () => setPagePickerOpen(true),
                insertFootnote: (target) => insertFootnotePair(target),
            }),
        [],
    );
    const slashItems = useMemo<SlashItem[]>(
        () =>
            blocks.map((block) => ({
                ...block,
                command: (target, range) => {
                    target.chain().focus().deleteRange(range).run();
                    block.run(target);
                },
            })),
        [blocks],
    );
    const slashItemsRef = useRef(slashItems);
    slashItemsRef.current = slashItems;

    const collabExtension = useMemo(() => {
        if (!collabPlugins || collabPlugins.length === 0) return null;
        return Extension.create({
            name: 'docYjsCollab',
            addKeyboardShortcuts() {
                return {
                    'Mod-z': () => yUndo(this.editor.state),
                    'Mod-y': () => yRedo(this.editor.state),
                    'Mod-Shift-z': () => yRedo(this.editor.state),
                };
            },
            addProseMirrorPlugins() {
                return collabPlugins;
            },
        });
    }, [collabPlugins]);

    // A new document means a new editor instance; the person typing must not lose their place.
    const caretRef = useRef<{ doc: PmNode; from: number; to: number } | null>(null);
    const caretExtensionRef = useRef(collabExtension);
    if (caretExtensionRef.current !== collabExtension) {
        const previous = editorRef.current;
        if (caretExtensionRef.current && collabExtension && previous && !previous.isDestroyed && previous.isFocused) {
            const { from, to } = previous.state.selection;
            caretRef.current = { doc: previous.state.doc, from, to };
        }
        caretExtensionRef.current = collabExtension;
    }

    // TipTap reloads the whole view when an option changes identity, so these must survive a re-render.
    const extensions = useMemo(
        () => [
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
            DrawioBlockNode,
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
            CqlIssuesBlockNode,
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
        // eslint-disable-next-line react-hooks/exhaustive-deps
        [collabExtension],
    );
    const content = useMemo(
        () => (collabEnabled ? undefined : normalizeDocContent(initialContent)),
        [collabEnabled, initialContent],
    );
    const editorProps = useMemo<NonNullable<UseEditorOptions['editorProps']>>(
        () => ({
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
        }),
        [],
    );

    const editor = useEditor(
        {
            editable,
            extensions,
            content,
            onUpdate: ({ editor: ed }) => {
                callbacks.current.onChange(ed);
            },
            editorProps,
        },
        [collabExtension],
    );

    editorRef.current = editor;

    useEffect(() => {
        const caret = caretRef.current;
        if (!editor || !caret || caret.doc === editor.state.doc) return;
        caretRef.current = null;
        const at = (pos: number) => caretAfterReplace(caret.doc, editor.state.doc, pos);
        editor
            .chain()
            .setTextSelection({ from: at(caret.from), to: at(caret.to) })
            .focus(undefined, { scrollIntoView: false })
            .run();
    }, [editor]);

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

    const [yHistoryState, setYHistoryState] = useState<{ canUndo: boolean; canRedo: boolean }>({
        canUndo: false,
        canRedo: false,
    });

    useEffect(() => {
        if (!editor || !collabEnabled) {
            setYHistoryState({ canUndo: false, canRedo: false });
            return;
        }
        const yUndoState = yUndoPluginKey.getState(editor.state) as
            | {
                  undoManager?: {
                      undoStack: unknown[];
                      redoStack: unknown[];
                      on: (event: string, fn: () => void) => void;
                      off: (event: string, fn: () => void) => void;
                  };
              }
            | undefined;
        const manager = yUndoState?.undoManager;
        if (!manager) {
            setYHistoryState({ canUndo: false, canRedo: false });
            return;
        }
        const sync = () => {
            setYHistoryState({
                canUndo: manager.undoStack.length > 0,
                canRedo: manager.redoStack.length > 0,
            });
        };
        sync();
        manager.on('stack-item-added', sync);
        manager.on('stack-item-popped', sync);
        manager.on('stack-cleared', sync);
        return () => {
            manager.off('stack-item-added', sync);
            manager.off('stack-item-popped', sync);
            manager.off('stack-cleared', sync);
        };
    }, [editor, collabEnabled]);

    const state = useEditorState({
        editor,
        selector: ({ editor: ed }) => {
            if (!ed) return null;
            const canCommands = ed.can() as unknown as { undo?: () => boolean; redo?: () => boolean };
            const yUndoState = collabEnabledRef.current
                ? (yUndoPluginKey.getState(ed.state) as
                      | { undoManager?: { undoStack: unknown[]; redoStack: unknown[] } }
                      | undefined)
                : undefined;
            const empty = ed.isEmpty;
            const canUndo = yUndoState
                ? Boolean(yUndoState.undoManager?.undoStack.length)
                : typeof canCommands.undo === 'function'
                  ? canCommands.undo()
                  : false;
            const canRedo = yUndoState
                ? Boolean(yUndoState.undoManager?.redoStack.length)
                : typeof canCommands.redo === 'function'
                  ? canCommands.redo()
                  : false;
            return {
                empty,
                h1: ed.isActive('heading', { level: 1 }),
                h2: ed.isActive('heading', { level: 2 }),
                h3: ed.isActive('heading', { level: 3 }),
                h4: ed.isActive('heading', { level: 4 }),
                h5: ed.isActive('heading', { level: 5 }),
                h6: ed.isActive('heading', { level: 6 }),
                bold: ed.isActive('bold'),
                italic: ed.isActive('italic'),
                underline: ed.isActive('underline'),
                strike: ed.isActive('strike'),
                code: ed.isActive('code'),
                subscript: ed.isActive('subscript'),
                superscript: ed.isActive('superscript'),
                link: ed.isActive('link'),
                linkHref: (ed.getAttributes('link').href as string | undefined) ?? '',
                canUndo,
                canRedo,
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

    const shouldShowBubbleMenu = useCallback<NonNullable<BubbleMenuProps['shouldShow']>>(
        ({ state: s, from, to }) =>
            from !== to &&
            !(s.selection instanceof NodeSelection) &&
            s.doc.textBetween(from, to, ' ').trim().length > 0 &&
            (editable || canComment),
        [editable, canComment],
    );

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
    const isDockedToolbar = toolbarContainer !== undefined;
    const keyboardInset = useKeyboardInset();
    const toolbarNode =
        editable && state
            ? (() => {
                  const activeTextStyleLabel = state.h1
                      ? t('docs.editor.blockMenu.heading1')
                      : state.h2
                        ? t('docs.editor.blockMenu.heading2')
                        : state.h3
                          ? t('docs.editor.blockMenu.heading3')
                          : state.h4
                            ? t('docs.editor.cmdHeading4')
                            : state.h5
                              ? t('docs.editor.cmdHeading5')
                              : state.h6
                                ? t('docs.editor.cmdHeading6')
                                : state.blockquote
                                  ? t('ui.cmdBlockquote')
                                  : t('docs.editor.blockMenu.paragraph');
                  const hasMoreFormattingActive =
                      state.underline || state.strike || state.code || state.subscript || state.superscript;
                  const indentList = () => {
                      if (state.taskList) chain().sinkListItem('taskItem').run();
                      else chain().sinkListItem('listItem').run();
                  };
                  const outdentList = () => {
                      if (state.taskList) chain().liftListItem('taskItem').run();
                      else chain().liftListItem('listItem').run();
                  };
                  const toolbarItems = (
                      <>
                          {/* Group 1: AI / Voice */}
                          {aiEnabled && (
                              <EditorAiMenu
                                  editor={editor}
                                  spaceId={spaceId}
                                  contextTitle={pageTitle}
                                  suggestAs={currentUser}
                              />
                          )}
                          <EditorVoiceButton editor={editor} />

                          <Separator orientation="vertical" className="mx-1 h-4" />

                          <ToolbarButton
                              disabled={!(collabEnabled ? yHistoryState.canUndo : state.canUndo)}
                              label={`${t('ui.toolbarUndo')} (Ctrl+Z)`}
                              testId="toolbar-undo"
                              onClick={() => {
                                  if (collabEnabledRef.current) {
                                      yUndo(editor.state);
                                      editor.view.focus();
                                  } else {
                                      (chain() as unknown as { undo?: () => { run: () => boolean } }).undo?.().run();
                                  }
                              }}
                          >
                              <Undo2 className="h-3.5 w-3.5" />
                          </ToolbarButton>
                          <ToolbarButton
                              disabled={!(collabEnabled ? yHistoryState.canRedo : state.canRedo)}
                              label={`${t('ui.toolbarRedo')} (Ctrl+Y)`}
                              testId="toolbar-redo"
                              onClick={() => {
                                  if (collabEnabledRef.current) {
                                      yRedo(editor.state);
                                      editor.view.focus();
                                  } else {
                                      (chain() as unknown as { redo?: () => { run: () => boolean } }).redo?.().run();
                                  }
                              }}
                          >
                              <Redo2 className="h-3.5 w-3.5" />
                          </ToolbarButton>
                          <Separator orientation="vertical" className="mx-1 h-4" />

                          {/* Group 2: Text style, inline formatting, lists, colors */}
                          <DropdownMenu>
                              <DropdownMenuTrigger asChild>
                                  <Button
                                      type="button"
                                      variant="ghost"
                                      size="sm"
                                      onMouseDown={(e) => e.preventDefault()}
                                      data-testid="toolbar-text-style"
                                      className="h-7 gap-1 px-2 text-xs font-medium text-[var(--text-primary)]"
                                  >
                                      <span>{activeTextStyleLabel}</span>
                                      <ChevronDown className="h-3 w-3 text-[var(--text-muted)]" />
                                  </Button>
                              </DropdownMenuTrigger>
                              <DropdownMenuContent align="start" className="w-64 p-1">
                                  {(() => {
                                      const isNormal =
                                          !state.h1 &&
                                          !state.h2 &&
                                          !state.h3 &&
                                          !state.h4 &&
                                          !state.h5 &&
                                          !state.h6 &&
                                          !state.blockquote;
                                      return (
                                          <DropdownMenuItem
                                              onSelect={() => chain().setParagraph().run()}
                                              className={`gap-2.5 border-l-2 py-1.5 pr-2.5 pl-2 ${
                                                  isNormal
                                                      ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                                      : 'border-transparent'
                                              }`}
                                          >
                                              <span
                                                  className={`inline-flex w-6 shrink-0 items-center justify-center font-sans text-sm font-medium ${
                                                      isNormal ? 'text-[var(--accent-fg)]' : 'text-[var(--text-muted)]'
                                                  }`}
                                              >
                                                  T
                                              </span>
                                              <span className="text-sm font-normal">
                                                  {t('docs.editor.blockMenu.paragraph')}
                                              </span>
                                              <ShortcutBadge keys="Ctrl+Alt+0" />
                                          </DropdownMenuItem>
                                      );
                                  })()}
                                  {([1, 2, 3, 4, 5, 6] as const).map((lvl) => {
                                      const isActive = state[`h${lvl}` as 'h1' | 'h2' | 'h3' | 'h4' | 'h5' | 'h6'];
                                      const label =
                                          lvl <= 3
                                              ? t(
                                                    `docs.editor.blockMenu.heading${lvl}` as
                                                        | 'docs.editor.blockMenu.heading1'
                                                        | 'docs.editor.blockMenu.heading2'
                                                        | 'docs.editor.blockMenu.heading3',
                                                )
                                              : t(
                                                    `docs.editor.cmdHeading${lvl}` as
                                                        | 'docs.editor.cmdHeading4'
                                                        | 'docs.editor.cmdHeading5'
                                                        | 'docs.editor.cmdHeading6',
                                                );
                                      const headingClass =
                                          lvl === 1
                                              ? 'text-[20px] font-semibold leading-tight'
                                              : lvl === 2
                                                ? 'text-[17px] font-semibold leading-tight'
                                                : lvl === 3
                                                  ? 'text-[15px] font-semibold leading-tight'
                                                  : lvl === 4
                                                    ? 'text-[13.5px] font-semibold leading-tight'
                                                    : lvl === 5
                                                      ? 'text-[12.5px] font-semibold leading-tight'
                                                      : 'text-[11px] font-semibold uppercase tracking-wide';
                                      return (
                                          <DropdownMenuItem
                                              key={lvl}
                                              onSelect={() => chain().toggleHeading({ level: lvl }).run()}
                                              className={`gap-2.5 border-l-2 py-1.5 pr-2.5 pl-2 ${
                                                  isActive
                                                      ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                                      : 'border-transparent'
                                              }`}
                                          >
                                              <span
                                                  className={`inline-flex w-6 shrink-0 items-center justify-center font-sans text-xs font-medium ${
                                                      isActive ? 'text-[var(--accent-fg)]' : 'text-[var(--text-muted)]'
                                                  }`}
                                              >
                                                  H<sub className="text-[9px]">{lvl}</sub>
                                              </span>
                                              <span className={headingClass}>{label}</span>
                                              <ShortcutBadge keys={`Ctrl+Alt+${lvl}`} />
                                          </DropdownMenuItem>
                                      );
                                  })}
                                  <DropdownMenuSeparator />
                                  <DropdownMenuItem
                                      onSelect={() => chain().toggleBlockquote().run()}
                                      className={`gap-2.5 border-l-2 py-1.5 pr-2.5 pl-2 ${
                                          state.blockquote
                                              ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                              : 'border-transparent'
                                      }`}
                                  >
                                      <span
                                          className={`inline-flex w-6 shrink-0 items-center justify-center ${
                                              state.blockquote ? 'text-[var(--accent-fg)]' : 'text-[var(--text-muted)]'
                                          }`}
                                      >
                                          <Quote className="h-3.5 w-3.5" />
                                      </span>
                                      <span className="text-sm font-normal">{t('ui.cmdBlockquote')}</span>
                                      <ShortcutBadge keys="Ctrl+Shift+9" />
                                  </DropdownMenuItem>
                              </DropdownMenuContent>
                          </DropdownMenu>

                          <ToolbarButton
                              active={state.bold}
                              label={`${t('ui.toolbarBold')} (Ctrl+B)`}
                              onClick={() => chain().toggleBold().run()}
                          >
                              <Bold className="h-3.5 w-3.5" />
                          </ToolbarButton>
                          <ToolbarButton
                              active={state.italic}
                              label={`${t('ui.toolbarItalic')} (Ctrl+I)`}
                              onClick={() => chain().toggleItalic().run()}
                          >
                              <Italic className="h-3.5 w-3.5" />
                          </ToolbarButton>
                          <ToolbarButton
                              active={state.underline}
                              label={`${t('docs.editor.underline')} (Ctrl+U)`}
                              onClick={() => chain().toggleUnderline().run()}
                          >
                              <Underline className="h-3.5 w-3.5" />
                          </ToolbarButton>
                          <DropdownMenu>
                              <Tooltip>
                                  <TooltipTrigger asChild>
                                      <DropdownMenuTrigger asChild>
                                          <Button
                                              type="button"
                                              variant="ghost"
                                              size="icon"
                                              aria-label={t('docs.editor.moreFormatting')}
                                              data-testid="toolbar-more-formatting"
                                              onMouseDown={(e) => e.preventDefault()}
                                              className={`h-7 w-5 px-0 ${
                                                  hasMoreFormattingActive
                                                      ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                                      : 'text-[var(--text-secondary)]'
                                              }`}
                                          >
                                              <ChevronDown className="h-3 w-3" />
                                          </Button>
                                      </DropdownMenuTrigger>
                                  </TooltipTrigger>
                                  <TooltipContent>{t('docs.editor.moreFormatting')}</TooltipContent>
                              </Tooltip>
                              <DropdownMenuContent align="start" className="w-64 p-1">
                                  <DropdownMenuItem
                                      onSelect={() => chain().toggleBold().run()}
                                      className={`gap-2.5 border-l-2 py-1.5 pr-2.5 pl-2 ${
                                          state.bold
                                              ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                              : 'border-transparent'
                                      }`}
                                  >
                                      <span className="inline-flex w-6 shrink-0 items-center justify-center">
                                          <Bold className="h-3.5 w-3.5" />
                                      </span>
                                      <span>{t('ui.toolbarBold')}</span>
                                      <ShortcutBadge keys="Ctrl+B" />
                                  </DropdownMenuItem>
                                  <DropdownMenuItem
                                      onSelect={() => chain().toggleItalic().run()}
                                      className={`gap-2.5 border-l-2 py-1.5 pr-2.5 pl-2 ${
                                          state.italic
                                              ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                              : 'border-transparent'
                                      }`}
                                  >
                                      <span className="inline-flex w-6 shrink-0 items-center justify-center">
                                          <Italic className="h-3.5 w-3.5" />
                                      </span>
                                      <span>{t('ui.toolbarItalic')}</span>
                                      <ShortcutBadge keys="Ctrl+I" />
                                  </DropdownMenuItem>
                                  <DropdownMenuItem
                                      onSelect={() => chain().toggleUnderline().run()}
                                      className={`gap-2.5 border-l-2 py-1.5 pr-2.5 pl-2 ${
                                          state.underline
                                              ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                              : 'border-transparent'
                                      }`}
                                  >
                                      <span className="inline-flex w-6 shrink-0 items-center justify-center">
                                          <Underline className="h-3.5 w-3.5" />
                                      </span>
                                      <span>{t('docs.editor.underline')}</span>
                                      <ShortcutBadge keys="Ctrl+U" />
                                  </DropdownMenuItem>
                                  <DropdownMenuItem
                                      onSelect={() => chain().toggleStrike().run()}
                                      className={`gap-2.5 border-l-2 py-1.5 pr-2.5 pl-2 ${
                                          state.strike
                                              ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                              : 'border-transparent'
                                      }`}
                                  >
                                      <span className="inline-flex w-6 shrink-0 items-center justify-center">
                                          <Strikethrough className="h-3.5 w-3.5" />
                                      </span>
                                      <span>{t('ui.toolbarStrike')}</span>
                                      <ShortcutBadge keys="Ctrl+Shift+S" />
                                  </DropdownMenuItem>
                                  <DropdownMenuItem
                                      onSelect={() => chain().toggleCode().run()}
                                      className={`gap-2.5 border-l-2 py-1.5 pr-2.5 pl-2 ${
                                          state.code
                                              ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                              : 'border-transparent'
                                      }`}
                                  >
                                      <span className="inline-flex w-6 shrink-0 items-center justify-center">
                                          <Code className="h-3.5 w-3.5" />
                                      </span>
                                      <span>{t('docs.editor.inlineCode')}</span>
                                      <ShortcutBadge keys="Ctrl+Shift+M" />
                                  </DropdownMenuItem>
                                  <DropdownMenuItem
                                      onSelect={() => chain().toggleSubscript().run()}
                                      data-testid="toolbar-subscript"
                                      className={`gap-2.5 border-l-2 py-1.5 pr-2.5 pl-2 ${
                                          state.subscript
                                              ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                              : 'border-transparent'
                                      }`}
                                  >
                                      <span className="inline-flex w-6 shrink-0 items-center justify-center">
                                          <SubscriptIcon className="h-3.5 w-3.5" />
                                      </span>
                                      <span>{t('docs.editor.subscript')}</span>
                                      <ShortcutBadge keys="Ctrl+Shift+," />
                                  </DropdownMenuItem>
                                  <DropdownMenuItem
                                      onSelect={() => chain().toggleSuperscript().run()}
                                      data-testid="toolbar-superscript"
                                      className={`gap-2.5 border-l-2 py-1.5 pr-2.5 pl-2 ${
                                          state.superscript
                                              ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                              : 'border-transparent'
                                      }`}
                                  >
                                      <span className="inline-flex w-6 shrink-0 items-center justify-center">
                                          <SuperscriptIcon className="h-3.5 w-3.5" />
                                      </span>
                                      <span>{t('docs.editor.superscript')}</span>
                                      <ShortcutBadge keys="Ctrl+Shift+." />
                                  </DropdownMenuItem>
                                  <DropdownMenuSeparator />
                                  <DropdownMenuItem
                                      onSelect={() => chain().unsetAllMarks().clearNodes().run()}
                                      className="gap-2.5 border-l-2 border-transparent py-1.5 pr-2.5 pl-2"
                                  >
                                      <span className="inline-flex w-6 shrink-0 items-center justify-center">
                                          <RemoveFormatting className="h-3.5 w-3.5" />
                                      </span>
                                      <span>{t('docs.editor.clearFormatting')}</span>
                                      <ShortcutBadge keys="Ctrl+\" />
                                  </DropdownMenuItem>
                              </DropdownMenuContent>
                          </DropdownMenu>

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

                          <Separator orientation="vertical" className="mx-1 h-4" />

                          <ToolbarButton
                              active={state.bulletList}
                              label={`${t('ui.cmdBulletList')} (Ctrl+Shift+8)`}
                              onClick={() => chain().toggleBulletList().run()}
                          >
                              <List className="h-3.5 w-3.5" />
                          </ToolbarButton>
                          <ToolbarButton
                              active={state.orderedList}
                              label={`${t('ui.cmdOrderedList')} (Ctrl+Shift+7)`}
                              onClick={() => chain().toggleOrderedList().run()}
                          >
                              <ListOrdered className="h-3.5 w-3.5" />
                          </ToolbarButton>
                          <ToolbarButton
                              active={state.taskList}
                              label={`${t('ui.cmdChecklist')} (Ctrl+Shift+6)`}
                              onClick={() => chain().toggleTaskList().run()}
                          >
                              <CheckSquare className="h-3.5 w-3.5" />
                          </ToolbarButton>
                          <DropdownMenu>
                              <Tooltip>
                                  <TooltipTrigger asChild>
                                      <DropdownMenuTrigger asChild>
                                          <Button
                                              type="button"
                                              variant="ghost"
                                              size="icon"
                                              aria-label={t('docs.editor.listsMenu')}
                                              data-testid="toolbar-lists-menu"
                                              onMouseDown={(e) => e.preventDefault()}
                                              className="h-7 w-5 px-0 text-[var(--text-secondary)]"
                                          >
                                              <ChevronDown className="h-3 w-3" />
                                          </Button>
                                      </DropdownMenuTrigger>
                                  </TooltipTrigger>
                                  <TooltipContent>{t('docs.editor.listsMenu')}</TooltipContent>
                              </Tooltip>
                              <DropdownMenuContent align="start" className="w-56">
                                  <DropdownMenuItem onSelect={() => chain().toggleBulletList().run()}>
                                      <List className="h-3.5 w-3.5" />
                                      <span>{t('ui.cmdBulletList')}</span>
                                      <ShortcutBadge keys="Ctrl+Shift+8" />
                                  </DropdownMenuItem>
                                  <DropdownMenuItem onSelect={() => chain().toggleOrderedList().run()}>
                                      <ListOrdered className="h-3.5 w-3.5" />
                                      <span>{t('ui.cmdOrderedList')}</span>
                                      <ShortcutBadge keys="Ctrl+Shift+7" />
                                  </DropdownMenuItem>
                                  <DropdownMenuItem onSelect={() => chain().toggleTaskList().run()}>
                                      <CheckSquare className="h-3.5 w-3.5" />
                                      <span>{t('ui.cmdChecklist')}</span>
                                      <ShortcutBadge keys="Ctrl+Shift+6" />
                                  </DropdownMenuItem>
                                  <DropdownMenuSeparator />
                                  <DropdownMenuItem onSelect={outdentList}>
                                      <IndentDecrease className="h-3.5 w-3.5" />
                                      <span>{t('docs.editor.outdent')}</span>
                                      <ShortcutBadge keys="Shift+Tab" />
                                  </DropdownMenuItem>
                                  <DropdownMenuItem onSelect={indentList}>
                                      <IndentIncrease className="h-3.5 w-3.5" />
                                      <span>{t('docs.editor.indent')}</span>
                                      <ShortcutBadge keys="Tab" />
                                  </DropdownMenuItem>
                              </DropdownMenuContent>
                          </DropdownMenu>

                          <Separator orientation="vertical" className="mx-1 h-4" />

                          <LinkPopover
                              active={state.link}
                              href={state.linkHref}
                              label={`${t('docs.editor.link')} (Ctrl+K)`}
                              placeholder={t('docs.editor.linkUrlPlaceholder')}
                              applyLabel={t('docs.editor.applyLink')}
                              removeLabel={t('docs.editor.removeLink')}
                              onApply={(url) => chain().extendMarkRange('link').setLink({ href: url }).run()}
                              onRemove={() => chain().extendMarkRange('link').unsetLink().run()}
                          />
                          <ToolbarButton label={t('ui.cmdUploadImage')} onClick={() => imageInputRef.current?.click()}>
                              <ImagePlus className="h-3.5 w-3.5" />
                          </ToolbarButton>
                          <ToolbarButton
                              label={t('ui.cmdTable')}
                              onClick={() => chain().insertTable({ rows: 3, cols: 3, withHeaderRow: true }).run()}
                          >
                              <TableIcon className="h-3.5 w-3.5" />
                          </ToolbarButton>
                          <TableSizePopover
                              label={t('docs.editor.tableSize')}
                              onSelect={(rows, cols) => chain().insertTable({ rows, cols, withHeaderRow: true }).run()}
                          />
                          <EditorInsertMenu
                              items={blocks.map((block) => ({
                                  id: block.id,
                                  titleKey: block.titleKey,
                                  descriptionKey: block.descriptionKey,
                                  title: t(block.titleKey),
                                  description: t(block.descriptionKey),
                                  icon: <block.icon className="h-4 w-4" />,
                                  iconTileClass: block.iconTileClass,
                                  shortcut: block.shortcut,
                                  keywords: block.keywords,
                                  category: block.category,
                                  testId: block.testId,
                                  onSelect: () => block.run(editor),
                              }))}
                          />

                          <Popover>
                              <Tooltip>
                                  <TooltipTrigger asChild>
                                      <PopoverTrigger asChild>
                                          <Button
                                              type="button"
                                              variant="ghost"
                                              size="icon"
                                              aria-label={t('docs.editor.moreTools')}
                                              data-testid="toolbar-more"
                                              onMouseDown={(e) => e.preventDefault()}
                                              className="h-7 w-7 text-[var(--text-secondary)]"
                                          >
                                              <MoreHorizontal className="h-3.5 w-3.5" />
                                          </Button>
                                      </PopoverTrigger>
                                  </TooltipTrigger>
                                  <TooltipContent>{t('docs.editor.moreTools')}</TooltipContent>
                              </Tooltip>
                              <PopoverContent align="end" className="flex w-auto items-center gap-0.5 p-1">
                                  {onOpenHistory && (
                                      <ToolbarButton
                                          label={t('docs.editor.viewHistory')}
                                          testId="toolbar-history"
                                          onClick={onOpenHistory}
                                      >
                                          <History className="h-3.5 w-3.5" />
                                      </ToolbarButton>
                                  )}

                                  {onToggleToolbarPin && (
                                      <>
                                          <ToolbarButton
                                              active={toolbarPinned}
                                              label={
                                                  toolbarPinned
                                                      ? t('docs.editor.unpinToolbar')
                                                      : t('docs.editor.pinToolbar')
                                              }
                                              testId="toolbar-pin-toggle"
                                              onClick={onToggleToolbarPin}
                                          >
                                              {toolbarPinned ? (
                                                  <PinOff className="h-3.5 w-3.5" />
                                              ) : (
                                                  <Pin className="h-3.5 w-3.5" />
                                              )}
                                          </ToolbarButton>
                                      </>
                                  )}
                              </PopoverContent>
                          </Popover>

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
                                  <ToolbarButton
                                      label={t('docs.editor.addRow')}
                                      onClick={() => chain().addRowAfter().run()}
                                  >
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
                      </>
                  );

                  return isDockedToolbar ? (
                      <div
                          className={`flex items-center overflow-x-auto border-b border-[var(--border-default)] bg-[var(--bg-elevated)] px-3 py-1.5 scrollbar-none print:hidden ${PHONE_TOOLBAR}`}
                          style={{ bottom: keyboardInset }}
                          data-testid="doc-editor-toolbar"
                      >
                          <div className="flex shrink-0 items-center gap-0.5">{toolbarItems}</div>
                      </div>
                  ) : (
                      <div
                          className={`${
                              onToggleToolbarPin
                                  ? 'mb-4 flex flex-wrap items-center gap-0.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-1.5 py-1 shadow-2xs print:hidden'
                                  : 'sticky top-2 z-20 -mx-1 mb-4 flex flex-wrap items-center gap-0.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)]/95 px-1.5 py-1 shadow-xs backdrop-blur-xs print:hidden'
                          } ${PHONE_TOOLBAR}`}
                          style={{ bottom: keyboardInset || undefined }}
                          data-testid="doc-editor-toolbar"
                      >
                          {toolbarItems}
                      </div>
                  );
              })()
            : null;

    return (
        <div
            ref={editorContainerRef}
            className={`doc-editor ${focusMode ? 'doc-focus-mode' : ''}`}
            data-testid="document-editor"
            data-focus-mode={focusMode ? 'true' : 'false'}
        >
            {isDockedToolbar
                ? toolbarContainer && toolbarNode
                    ? createPortal(toolbarNode, toolbarContainer)
                    : null
                : toolbarNode}

            <input ref={imageInputRef} type="file" accept="image/*" className="hidden" onChange={handlePick} />
            <input ref={fileInputRef} type="file" className="hidden" onChange={handlePick} />

            <BubbleMenu editor={editor} options={BUBBLE_MENU_OPTIONS} shouldShow={shouldShowBubbleMenu}>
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
                                active={editor.isActive('underline')}
                                label={t('docs.editor.underline')}
                                onClick={() => chain().toggleUnderline().run()}
                            >
                                <Underline className="h-3.5 w-3.5" />
                            </ToolbarButton>
                            <LinkPopover
                                active={editor.isActive('link')}
                                href={(editor.getAttributes('link').href as string | undefined) ?? ''}
                                label={t('docs.editor.link')}
                                placeholder={t('docs.editor.linkUrlPlaceholder')}
                                applyLabel={t('docs.editor.applyLink')}
                                removeLabel={t('docs.editor.removeLink')}
                                onApply={(url) => chain().extendMarkRange('link').setLink({ href: url }).run()}
                                onRemove={() => chain().extendMarkRange('link').unsetLink().run()}
                            />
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
                        <ToolbarButton
                            label={t('docs.editor.addComment')}
                            testId="bubble-add-comment"
                            onClick={() => {
                                const sel = selectionPayload();
                                if (sel) onAddComment(sel);
                            }}
                        >
                            <MessageSquarePlus className="h-3.5 w-3.5" />
                        </ToolbarButton>
                    )}
                    {editable && canCreateIssue && onCreateIssue && (
                        <ToolbarButton
                            label={t('docs.editor.createIssue')}
                            testId="bubble-create-issue"
                            onClick={() => {
                                const sel = selectionPayload();
                                if (sel) onCreateIssue(sel);
                            }}
                        >
                            <FilePlus2 className="h-3.5 w-3.5" />
                        </ToolbarButton>
                    )}
                    <ToolbarButton
                        label={t('docs.editor.copySelectionAsMarkdown')}
                        testId="bubble-copy-markdown"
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
                    </ToolbarButton>
                </div>
            </BubbleMenu>

            {/* An empty page keeps its starting actions right under the first line. */}
            <EditableContext.Provider value={editable}>
                <EditorContent
                    editor={editor}
                    className={
                        editable && state?.empty && emptyState
                            ? '[&_.tiptap-prose]:min-h-0 [&_.tiptap-prose]:pb-4'
                            : undefined
                    }
                />
            </EditableContext.Provider>
            {editable && state?.empty && emptyState?.(editor)}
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
                                            <span className="w-4 text-center">
                                                {p.icon_emoji ?? <DocPageIcon className="size-4" />}
                                            </span>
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
