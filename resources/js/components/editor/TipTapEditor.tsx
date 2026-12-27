import { Link } from '@inertiajs/react';
import CodeBlockLowlight from '@tiptap/extension-code-block-lowlight';
import Image from '@tiptap/extension-image';
import Mention from '@tiptap/extension-mention';
import Placeholder from '@tiptap/extension-placeholder';
import { Table } from '@tiptap/extension-table';
import { TableCell } from '@tiptap/extension-table-cell';
import { TableHeader } from '@tiptap/extension-table-header';
import { TableRow } from '@tiptap/extension-table-row';
import TaskItem from '@tiptap/extension-task-item';
import TaskList from '@tiptap/extension-task-list';
import {
    type Editor,
    EditorContent,
    Extension,
    mergeAttributes,
    Node,
    type NodeViewProps,
    NodeViewWrapper,
    ReactNodeViewRenderer,
    ReactRenderer,
    useEditor,
} from '@tiptap/react';
import StarterKit from '@tiptap/starter-kit';
import Suggestion, { type SuggestionOptions, type SuggestionProps } from '@tiptap/suggestion';
import { EmbeddedJqlTable } from './EmbeddedJqlTable';
import { common, createLowlight } from 'lowlight';
import {
    Activity,
    AlertTriangle,
    Bold,
    BookOpen,
    Check,
    CheckSquare,
    Code2,
    Copy,
    ExternalLink,
    Eye,
    GitBranch,
    GitMerge,
    GitPullRequest,
    Globe,
    Heading1,
    Heading2,
    ImagePlus,
    Italic,
    Layers,
    List,
    ListOrdered,
    type LucideIcon,
    Minus,
    Quote,
    Strikethrough,
    Table as TableIcon,
    Users,
} from 'lucide-react';
import {
    createContext,
    Fragment,
    forwardRef,
    useContext,
    useEffect,
    useImperativeHandle,
    useMemo,
    useRef,
    useState,
} from 'react';
import { toast } from 'sonner';
import { uploadFile } from '@/components/issues/uploadFile';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { type TranslationKey, useTranslation } from '@/i18n';
import { extractHeadings } from '@/lib/docsApi';
import { rememberCommandId, searchCommands, splitRecent } from '@/lib/slashSearch';
import { isSafeCssColor, isSafeUrl, isValidIsoDate, normalizeDocContent } from '@/lib/markdownAst';
import { EditorAiMenu, EditorVoiceButton } from './EditorAssistControls';
import { AnchorBadge } from './extensions/AnchorNode';
import { BlockDragHandleExtension } from './extensions/BlockDragHandleExtension';
import { normalizeTone } from './extensions/CalloutNode';
import { CodeBlockEnhancedCard } from './extensions/CodeBlockEnhancedNode';
import { DateInlinePill } from './extensions/DateInlineNode';
import { AiEnabledContext, useDocEditorContext } from './extensions/DocEditorContext';
import {
    ContentByLabelCard,
    type ContentByLabelScope,
    InlineTasksReportCard,
    type InlineTaskScope,
    type InlineTaskStatus,
    PagePropertiesReportCard,
} from './extensions/DynamicReportNodes';
import { ExcerptIncludeCard } from './extensions/ExcerptNodes';
import {
    FootnoteDefinitionCard,
    FootnoteDefinitionNode,
    FootnoteReferenceNode,
    FootnoteReferencePill,
} from './extensions/FootnoteNodes';
import { LiveIssueEmbed } from './extensions/IssueEmbedNode';
import { layoutColumnsGridClass, normalizeColumnsCount } from './extensions/LayoutColumnsNode';
import { MathBlockCard, MathBlockNode, MathInlineNode, MathInlinePill } from './extensions/MathNodes';
import { MediaEmbedBlock } from './extensions/MediaEmbedNode';
import { RenderedDrawioBlock } from '@/components/docs/DrawioDiagram';
import { MermaidDiagramView } from './extensions/MermaidBlockNode';
import { PageEmbedCard } from './extensions/PageEmbedNode';
import { normalizeBadgeColor, StatusBadgeNode, StatusBadgePill } from './extensions/StatusBadgeNode';
import type { IssuePreviewDto, MentionSearchResponse } from '@/types/issue';
import type { SmartLinkMetadataDto } from '@/types/enterprise-integrations';

export const lowlight = createLowlight(common);

type MentionChoice = {
    id: string;
    label: string;
    type: 'user' | 'team';
    subtitle: string;
    handle?: string;
};

export type SlashItem = {
    id?: string;
    titleKey: TranslationKey;
    descriptionKey: TranslationKey;
    keywords?: string[];
    shortcut?: string;
    icon?: LucideIcon;
    command: (editor: Editor, range: { from: number; to: number }) => void;
};

export const SLASH_ITEMS: SlashItem[] = [
    {
        titleKey: 'ui.cmdHeading1',
        descriptionKey: 'ui.cmdHeading1Desc',
        icon: Heading1,
        keywords: ['h1', 'tieu de'],
        command: (editor, range) => editor.chain().focus().deleteRange(range).setHeading({ level: 1 }).run(),
    },
    {
        titleKey: 'ui.cmdHeading2',
        descriptionKey: 'ui.cmdHeading2Desc',
        icon: Heading2,
        keywords: ['h2', 'tieu de'],
        command: (editor, range) => editor.chain().focus().deleteRange(range).setHeading({ level: 2 }).run(),
    },
    {
        titleKey: 'ui.cmdBulletList',
        descriptionKey: 'ui.cmdBulletListDesc',
        icon: List,
        keywords: ['bullet', 'danh sach'],
        command: (editor, range) => editor.chain().focus().deleteRange(range).toggleBulletList().run(),
    },
    {
        titleKey: 'ui.cmdChecklist',
        descriptionKey: 'ui.cmdChecklistDesc',
        icon: CheckSquare,
        keywords: ['todo', 'viec can lam'],
        command: (editor, range) => editor.chain().focus().deleteRange(range).toggleTaskList().run(),
    },
    {
        titleKey: 'ui.cmdCodeBlock',
        descriptionKey: 'ui.cmdCodeBlockDesc',
        icon: Code2,
        keywords: ['code', 'ma nguon'],
        command: (editor, range) => editor.chain().focus().deleteRange(range).toggleCodeBlock().run(),
    },
    {
        titleKey: 'ui.cmdTable',
        descriptionKey: 'ui.cmdTableDesc',
        icon: TableIcon,
        keywords: ['table', 'bang'],
        command: (editor, range) =>
            editor.chain().focus().deleteRange(range).insertTable({ rows: 3, cols: 3, withHeaderRow: true }).run(),
    },
    {
        titleKey: 'ui.cmdBlockquote',
        descriptionKey: 'ui.cmdBlockquoteDesc',
        icon: Quote,
        keywords: ['quote', 'trich dan'],
        command: (editor, range) => editor.chain().focus().deleteRange(range).toggleBlockquote().run(),
    },
    {
        titleKey: 'ui.cmdDivider',
        descriptionKey: 'ui.cmdDividerDesc',
        icon: Minus,
        keywords: ['divider', 'duong ke'],
        command: (editor, range) => editor.chain().focus().deleteRange(range).setHorizontalRule().run(),
    },
];

export type PopupRef = {
    onKeyDown: (props: { event: KeyboardEvent }) => boolean;
};

const MentionSuggestionList = forwardRef<PopupRef, SuggestionProps<MentionChoice>>((props, ref) => {
    const { t } = useTranslation();
    const [selectedIndex, setSelectedIndex] = useState(0);

    useEffect(() => {
        setSelectedIndex(0);
    }, [props.items]);

    const selectItem = (index: number) => {
        const item = props.items[index];
        if (!item) return;
        props.command({
            id: item.id,
            label: item.label,
            type: item.type,
            handle: item.handle,
        } as Record<string, unknown>);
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
            if (event.key === 'Enter' && props.items.length > 0) {
                selectItem(selectedIndex);
                return true;
            }
            return false;
        },
    }));

    return (
        <div
            data-testid="mention-suggestion-menu"
            className="z-50 w-72 overflow-hidden rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-1 shadow-lg"
        >
            {props.items.length === 0 ? (
                <div className="px-2.5 py-2 text-xs text-[var(--text-muted)]">{t('ui.noMatchingTeammates')}</div>
            ) : (
                props.items.map((item, idx) => (
                    <button
                        key={item.id}
                        type="button"
                        onClick={() => selectItem(idx)}
                        className={`flex w-full items-center gap-2 rounded-md px-2.5 py-1.5 text-left text-xs cursor-pointer ${
                            idx === selectedIndex
                                ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                : 'text-[var(--text-primary)] hover:bg-[var(--bg-hover)]'
                        }`}
                    >
                        {item.type === 'team' ? (
                            <Users className="h-3.5 w-3.5 shrink-0 text-[var(--accent-fg)]" />
                        ) : (
                            <span className="flex h-5 w-5 shrink-0 items-center justify-center rounded-full bg-[var(--accent-primary)] text-[10px] font-bold text-white">
                                {item.label.slice(0, 1).toUpperCase()}
                            </span>
                        )}
                        <div className="min-w-0 flex-1">
                            <p className="truncate font-medium">@{item.label}</p>
                            <p className="truncate text-[10px] text-[var(--text-muted)]">{item.subtitle}</p>
                        </div>
                        <Badge variant="outline" className="text-[9px] uppercase">
                            {item.type}
                        </Badge>
                    </button>
                ))
            )}
        </div>
    );
});
MentionSuggestionList.displayName = 'MentionSuggestionList';

const SlashSuggestionList = forwardRef<PopupRef, SuggestionProps<SlashItem>>((props, ref) => {
    const { t } = useTranslation();
    const [selectedIndex, setSelectedIndex] = useState(0);

    useEffect(() => {
        setSelectedIndex(0);
    }, [props.items]);

    const listRef = useRef<HTMLDivElement>(null);
    useEffect(() => {
        listRef.current?.querySelector('[aria-selected="true"]')?.scrollIntoView?.({ block: 'nearest' });
    }, [selectedIndex]);

    // Recently used blocks lead the list until something is typed.
    const groups = useMemo(() => (props.query ? null : splitRecent(props.items)), [props.items, props.query]);
    const items = groups ? [...groups.recent, ...groups.rest] : props.items;

    const selectItem = (index: number) => {
        const item = items[index];
        if (!item) return;
        if (item.id) rememberCommandId(item.id);
        props.command(item);
    };

    useImperativeHandle(ref, () => ({
        onKeyDown: ({ event }) => {
            if (event.key === 'ArrowUp') {
                setSelectedIndex((prev) => (prev + items.length - 1) % Math.max(items.length, 1));
                return true;
            }
            if (event.key === 'ArrowDown') {
                setSelectedIndex((prev) => (prev + 1) % Math.max(items.length, 1));
                return true;
            }
            if (event.key === 'Enter') {
                selectItem(selectedIndex);
                return true;
            }
            return false;
        },
    }));

    const heading = (label: string) => (
        <div className="px-2.5 pb-1 pt-1.5 text-[10px] font-semibold uppercase tracking-wide text-[var(--text-muted)]">
            {label}
        </div>
    );

    return (
        <div
            ref={listRef}
            role="listbox"
            data-testid="slash-command-menu"
            className="z-50 max-h-80 w-72 overflow-y-auto rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-1 shadow-lg scrollbar-thin"
        >
            {items.length === 0 ? (
                <div className="px-2.5 py-2 text-xs text-[var(--text-muted)]">{t('ui.noMatchingCommand')}</div>
            ) : (
                items.map((item, idx) => (
                    <Fragment key={item.id ?? item.titleKey}>
                        {groups && groups.recent.length > 0 && idx === 0 && heading(t('docs.editor.recentBlocks'))}
                        {groups &&
                            groups.recent.length > 0 &&
                            idx === groups.recent.length &&
                            heading(t('docs.editor.allBlocks'))}
                        <button
                            type="button"
                            role="option"
                            aria-selected={idx === selectedIndex}
                            onClick={() => selectItem(idx)}
                            className={`flex w-full items-center gap-2.5 rounded-md px-2 py-1.5 text-left text-xs cursor-pointer ${
                                idx === selectedIndex
                                    ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                    : 'text-[var(--text-primary)] hover:bg-[var(--bg-hover)]'
                            }`}
                        >
                            {item.icon && (
                                <span className="flex h-7 w-7 shrink-0 items-center justify-center rounded-md border border-[var(--border-default)] bg-[var(--bg-canvas)] text-[var(--text-secondary)]">
                                    <item.icon className="h-3.5 w-3.5" />
                                </span>
                            )}
                            <span className="min-w-0 flex-1">
                                <span className="block truncate font-semibold">{t(item.titleKey)}</span>
                                <span className="block truncate text-[10px] text-[var(--text-muted)]">
                                    {t(item.descriptionKey)}
                                </span>
                            </span>
                        </button>
                    </Fragment>
                ))
            )}
        </div>
    );
});
SlashSuggestionList.displayName = 'SlashSuggestionList';

export function createSuggestionRenderer<T>(
    Component: React.ForwardRefExoticComponent<SuggestionProps<T> & React.RefAttributes<PopupRef>>,
): SuggestionOptions<T>['render'] {
    return () => {
        let component: ReactRenderer<PopupRef> | null = null;
        let container: HTMLDivElement | null = null;

        const updatePosition = (clientRect?: (() => DOMRect | null) | null) => {
            if (!container || !clientRect) return;
            const rect = clientRect();
            if (!rect) return;
            container.style.position = 'fixed';
            container.style.left = `${Math.min(rect.left, window.innerWidth - 300)}px`;
            // At the bottom of the window the list opens upwards, so it never covers the line being written.
            const above = rect.bottom + 260 > window.innerHeight && rect.top > 260;
            container.style.top = above ? 'auto' : `${Math.min(rect.bottom + 6, window.innerHeight - 260)}px`;
            container.style.bottom = above ? `${window.innerHeight - rect.top + 6}px` : 'auto';
            container.style.zIndex = '9999';
        };

        return {
            onStart: (props) => {
                container = document.createElement('div');
                document.body.appendChild(container);
                component = new ReactRenderer(Component, {
                    props,
                    editor: props.editor,
                });
                container.appendChild(component.element);
                updatePosition(props.clientRect);
            },
            onUpdate: (props) => {
                component?.updateProps(props);
                updatePosition(props.clientRect);
            },
            onKeyDown: (props) => {
                if (props.event.key === 'Escape') {
                    container?.remove();
                    component?.destroy();
                    container = null;
                    component = null;
                    return true;
                }
                return component?.ref?.onKeyDown(props) ?? false;
            },
            onExit: () => {
                container?.remove();
                component?.destroy();
                container = null;
                component = null;
            },
        };
    };
}

export const SlashCommandExtension = Extension.create<{
    getTranslate: () => (key: TranslationKey) => string;
    getItems: () => SlashItem[];
}>({
    name: 'slashCommands',
    addOptions() {
        return {
            getTranslate: () => (key) => key,
            getItems: () => SLASH_ITEMS,
        };
    },
    addProseMirrorPlugins() {
        const getItems = this.options.getItems;
        return [
            Suggestion<SlashItem>({
                editor: this.editor,
                char: '/',
                startOfLine: false,
                items: ({ query }) => searchCommands(getItems(), query),
                command: ({ editor, range, props }) => {
                    props.command(editor, range);
                },
                render: createSuggestionRenderer(SlashSuggestionList),
            }),
        ];
    },
});

export const mentionSuggestion: Omit<SuggestionOptions<MentionChoice>, 'editor'> = {
    char: '@',
    items: async ({ query }) => {
        try {
            const res = await fetch(`/mentions/search?q=${encodeURIComponent(query)}`, {
                headers: { Accept: 'application/json' },
            });
            if (!res.ok) return [];
            const data = (await res.json()) as MentionSearchResponse;
            const users: MentionChoice[] = data.users.map((u) => ({
                id: u.mention_id,
                label: u.name,
                type: 'user',
                subtitle: u.job_title || u.email,
            }));
            const teams: MentionChoice[] = data.teams.map((tm) => ({
                id: tm.mention_id,
                label: tm.handle,
                type: 'team',
                subtitle: tm.name,
                handle: tm.handle,
            }));
            return [...users, ...teams];
        } catch {
            return [];
        }
    },
    render: createSuggestionRenderer(MentionSuggestionList),
};

export const CustomMention = Mention.extend({
    addAttributes() {
        return {
            ...this.parent?.(),
            type: {
                default: 'user',
                parseHTML: (element) => element.getAttribute('data-mention-type') || 'user',
                renderHTML: (attributes) => ({ 'data-mention-type': attributes.type || 'user' }),
            },
            handle: {
                default: null,
                parseHTML: (element) => element.getAttribute('data-mention-handle'),
                renderHTML: (attributes) => (attributes.handle ? { 'data-mention-handle': attributes.handle } : {}),
            },
        };
    },
});

function SmartLinkIcon({ kind }: { kind: string }) {
    switch (kind) {
        case 'confluence':
            return <BookOpen className="h-4 w-4 text-[#0C66E4]" />;
        case 'gitlab_mr':
            return <GitMerge className="h-4 w-4 text-[#E24329]" />;
        case 'github_pr':
            return <GitPullRequest className="h-4 w-4 text-[#1F845A]" />;
        case 'figma':
            return <Layers className="h-4 w-4 text-[#904EE2]" />;
        case 'grafana':
            return <Activity className="h-4 w-4 text-[#F46800]" />;
        case 'sentry':
            return <AlertTriangle className="h-4 w-4 text-[#E11D48]" />;
        default:
            return <Globe className="h-4 w-4 text-[var(--accent-fg)]" />;
    }
}

function SmartLinkCard({
    url,
    kind,
    title,
    description,
    siteName,
    providerLabel,
}: {
    url: string;
    kind: string;
    title?: string | null;
    description?: string | null;
    siteName?: string | null;
    providerLabel?: string | null;
}) {
    const { t } = useTranslation();
    let hostname = url;
    try {
        hostname = new URL(url).hostname;
    } catch {
        // Keep raw string
    }
    const resolvedProviderLabel =
        providerLabel && !(kind === 'generic' && providerLabel === 'Web Link')
            ? providerLabel
            : kind === 'generic'
              ? t('enterpriseIntegrations.smartLinks.webLink')
              : kind;

    return (
        <a
            href={url}
            target="_blank"
            rel="noreferrer"
            data-testid="smart-link-card"
            data-smart-link-kind={kind}
            className="my-1.5 flex items-start gap-3 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-3 text-left no-underline transition-colors hover:bg-[var(--bg-hover)]"
        >
            <div className="mt-0.5 flex h-8 w-8 shrink-0 items-center justify-center rounded-md border border-[var(--border-subtle)] bg-[var(--bg-elevated)]">
                <SmartLinkIcon kind={kind} />
            </div>
            <div className="min-w-0 flex-1 space-y-0.5">
                <div className="flex flex-wrap items-center gap-2">
                    <Badge variant="outline" className="text-[10px]">
                        {resolvedProviderLabel}
                    </Badge>
                    <span className="truncate text-[11px] text-[var(--text-muted)]">{siteName || hostname}</span>
                </div>
                <p className="truncate text-sm font-semibold text-[var(--text-primary)]">{title || url}</p>
                {description && <p className="line-clamp-2 text-xs text-[var(--text-secondary)]">{description}</p>}
            </div>
            <ExternalLink className="mt-1 h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
        </a>
    );
}

function SmartLinkEditorView({ node }: NodeViewProps) {
    const attrs = node.attrs as Partial<SmartLinkMetadataDto>;
    return (
        <NodeViewWrapper className="not-prose select-none">
            <SmartLinkCard
                url={attrs.url ?? ''}
                kind={String(attrs.kind ?? 'generic')}
                title={attrs.title}
                description={attrs.description}
                siteName={attrs.site_name}
                providerLabel={attrs.provider_label}
            />
        </NodeViewWrapper>
    );
}

export const SmartLinkNode = Node.create({
    name: 'smartLink',
    group: 'block',
    atom: true,
    selectable: true,
    draggable: true,
    addAttributes() {
        return {
            url: { default: '' },
            kind: { default: 'generic' },
            title: { default: null },
            description: { default: null },
            site_name: { default: null },
            icon_url: { default: null },
            image_url: { default: null },
            provider_label: { default: null },
        };
    },
    parseHTML() {
        return [{ tag: 'div[data-smart-link]' }];
    },
    renderHTML({ HTMLAttributes }) {
        return ['div', mergeAttributes({ 'data-smart-link': 'true' }, HTMLAttributes)];
    },
    addNodeView() {
        return ReactNodeViewRenderer(SmartLinkEditorView);
    },
});

export function isSmartLinkCandidate(text: string): boolean {
    if (!/^https?:\/\/\S+$/i.test(text)) return false;
    const lower = text.toLowerCase();
    return (
        lower.includes('confluence') ||
        lower.includes('/wiki/') ||
        lower.includes('viewpage.action') ||
        lower.includes('/-/merge_requests/') ||
        /github\.com\/[^/]+\/[^/]+\/pull\/\d+/.test(lower) ||
        lower.includes('figma.com') ||
        lower.includes('grafana') ||
        lower.includes('sentry')
    );
}

export async function resolveSmartLink(url: string): Promise<SmartLinkMetadataDto | null> {
    try {
        const res = await fetch(`/smart-links/resolve?url=${encodeURIComponent(url)}`, {
            headers: { Accept: 'application/json' },
        });
        if (!res.ok) return null;
        return (await res.json()) as SmartLinkMetadataDto;
    } catch {
        return null;
    }
}

// The server caps editor images at this size, whatever the attachment limit is.
const MAX_EDITOR_IMAGE_BYTES = 5 * 1024 * 1024;

export function TipTapEditor({
    value,
    onChange,
    placeholder,
    minHeight = '140px',
    testId,
    enableAi = true,
    aiEnabled: aiEnabledHere,
    aiProjectId,
    aiContextTitle,
    aiLabel,
    enableVoice = true,
    enableBlockMenu = true,
}: {
    value: Record<string, unknown> | null;
    onChange: (doc: Record<string, unknown>) => void;
    placeholder?: string;
    minHeight?: string;
    testId?: string;
    enableAi?: boolean;
    aiEnabled?: boolean;
    aiProjectId?: number;
    aiContextTitle?: string;
    aiLabel?: string;
    enableVoice?: boolean;
    enableBlockMenu?: boolean;
}) {
    const isAiSetUp = useContext(AiEnabledContext);
    const aiEnabled = aiEnabledHere ?? isAiSetUp;
    const { t } = useTranslation();
    const tRef = useRef(t);
    tRef.current = t;
    const effectivePlaceholder = placeholder ?? t('issues.descriptionPlaceholder');
    const fileInputRef = useRef<HTMLInputElement>(null);
    const editorRef = useRef<Editor | null>(null);

    const insertImages = async (files: File[]) => {
        for (const file of files) {
            const result = await uploadFile({
                url: '/uploads/editor-images',
                field: 'image',
                file,
                maxBytes: MAX_EDITOR_IMAGE_BYTES,
                t: tRef.current,
            });
            if (!result.ok || typeof result.data.url !== 'string') {
                const reason = result.ok ? tRef.current('issues.uploadError') : result.reason;
                toast.error(tRef.current('issues.uploadFailed', { name: file.name, reason }));
                continue;
            }
            const target = editorRef.current;
            if (target && !target.isDestroyed) target.chain().focus().setImage({ src: result.data.url }).run();
        }
    };

    const editor = useEditor({
        extensions: [
            StarterKit.configure({
                codeBlock: false,
            }),
            Placeholder.configure({
                placeholder: effectivePlaceholder,
            }),
            TaskList,
            TaskItem.configure({
                nested: true,
            }),
            Table.configure({
                resizable: false,
            }),
            TableRow,
            TableHeader,
            TableCell,
            Image.configure({
                inline: false,
                allowBase64: false,
            }),
            CodeBlockLowlight.configure({
                lowlight,
            }),
            SmartLinkNode,
            StatusBadgeNode,
            MathInlineNode,
            MathBlockNode,
            FootnoteReferenceNode,
            FootnoteDefinitionNode,
            CustomMention.configure({
                HTMLAttributes: {
                    class: 'tiptap-mention',
                },
                suggestion: mentionSuggestion,
            }),
            SlashCommandExtension.configure({
                getTranslate: () => tRef.current,
            }),
            ...(enableBlockMenu
                ? [
                      BlockDragHandleExtension.configure({
                          getTranslate: () => tRef.current,
                          canComment: () => false,
                          gutterPlacement: 'inside',
                          showAddButton: false,
                          showCopyLink: false,
                          showSyncBlock: false,
                          showOnHoverOnly: true,
                      }),
                  ]
                : []),
        ],
        content: normalizeDocContent(value),
        onUpdate: ({ editor: ed }) => {
            onChange(ed.getJSON() as Record<string, unknown>);
        },
        editorProps: {
            attributes: {
                class: `tiptap-prose focus:outline-none py-2.5 text-sm leading-relaxed ${enableBlockMenu ? 'pl-9 pr-3' : 'px-3'}`,
                style: `min-height: ${minHeight}`,
            },
            handlePaste: (_view, event) => {
                const images = Array.from(event.clipboardData?.files ?? []).filter((f) => f.type.startsWith('image/'));
                if (images.length > 0) {
                    event.preventDefault();
                    void insertImages(images);
                    return true;
                }
                const pastedText = event.clipboardData?.getData('text/plain')?.trim() ?? '';
                if (pastedText && isSmartLinkCandidate(pastedText)) {
                    event.preventDefault();
                    void resolveSmartLink(pastedText).then((meta) => {
                        const ed = editorRef.current;
                        if (!ed) return;
                        if (meta) {
                            ed.chain()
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
                            ed.chain().focus().insertContent(pastedText).run();
                        }
                    });
                    return true;
                }
                return false;
            },
            handleDrop: (_view, event) => {
                const images = Array.from(event.dataTransfer?.files ?? []).filter((f) => f.type.startsWith('image/'));
                if (images.length === 0) return false;
                event.preventDefault();
                void insertImages(images);
                return true;
            },
        },
    });

    editorRef.current = editor;

    useEffect(() => {
        if (!editor || !value) return;
        const normalized = normalizeDocContent(value);
        const currentJson = JSON.stringify(editor.getJSON());
        const nextJson = JSON.stringify(normalized);
        if (currentJson !== nextJson && !editor.isFocused) {
            editor.commands.setContent(normalized, { emitUpdate: false });
        }
    }, [editor, value]);

    if (!editor) return null;

    const handleImagePick = async (e: React.ChangeEvent<HTMLInputElement>) => {
        const file = e.target.files?.[0];
        if (!file) return;
        e.target.value = '';
        await insertImages([file]);
    };

    const toolbarBtn = (active: boolean, title: string, onClick: () => void, icon: React.ReactNode) => (
        <Button
            type="button"
            variant="ghost"
            size="icon"
            title={title}
            onClick={onClick}
            className={`h-7 w-7 ${active ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]' : 'text-[var(--text-secondary)]'}`}
        >
            {icon}
        </Button>
    );

    return (
        <div
            data-testid={testId}
            className="rounded-md border border-[var(--border-default)] bg-[var(--bg-canvas)] focus-within:border-[var(--accent-primary)] focus-within:ring-1 focus-within:ring-[var(--accent-primary)]"
        >
            <div className="flex flex-wrap items-center gap-0.5 rounded-t-[calc(0.375rem-1px)] border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 py-1">
                {enableAi && aiEnabled && (
                    <>
                        <EditorAiMenu
                            editor={editor}
                            aiEnabled={aiEnabled}
                            projectId={aiProjectId}
                            contextTitle={aiContextTitle}
                            label={aiLabel}
                        />
                        <span aria-hidden="true" className="mx-1 h-4 w-px bg-[var(--border-default)]" />
                    </>
                )}
                {toolbarBtn(
                    editor.isActive('heading', { level: 1 }),
                    t('ui.cmdHeading1'),
                    () => editor.chain().focus().toggleHeading({ level: 1 }).run(),
                    <Heading1 className="h-3.5 w-3.5" />,
                )}
                {toolbarBtn(
                    editor.isActive('heading', { level: 2 }),
                    t('ui.cmdHeading2'),
                    () => editor.chain().focus().toggleHeading({ level: 2 }).run(),
                    <Heading2 className="h-3.5 w-3.5" />,
                )}
                {toolbarBtn(
                    editor.isActive('bold'),
                    t('ui.toolbarBold'),
                    () => editor.chain().focus().toggleBold().run(),
                    <Bold className="h-3.5 w-3.5" />,
                )}
                {toolbarBtn(
                    editor.isActive('italic'),
                    t('ui.toolbarItalic'),
                    () => editor.chain().focus().toggleItalic().run(),
                    <Italic className="h-3.5 w-3.5" />,
                )}
                {toolbarBtn(
                    editor.isActive('strike'),
                    t('ui.toolbarStrike'),
                    () => editor.chain().focus().toggleStrike().run(),
                    <Strikethrough className="h-3.5 w-3.5" />,
                )}
                {toolbarBtn(
                    editor.isActive('bulletList'),
                    t('ui.cmdBulletList'),
                    () => editor.chain().focus().toggleBulletList().run(),
                    <List className="h-3.5 w-3.5" />,
                )}
                {toolbarBtn(
                    editor.isActive('orderedList'),
                    t('ui.cmdOrderedList'),
                    () => editor.chain().focus().toggleOrderedList().run(),
                    <ListOrdered className="h-3.5 w-3.5" />,
                )}
                {toolbarBtn(
                    editor.isActive('taskList'),
                    t('ui.cmdChecklist'),
                    () => editor.chain().focus().toggleTaskList().run(),
                    <CheckSquare className="h-3.5 w-3.5" />,
                )}
                {toolbarBtn(
                    editor.isActive('blockquote'),
                    t('ui.cmdBlockquote'),
                    () => editor.chain().focus().toggleBlockquote().run(),
                    <Quote className="h-3.5 w-3.5" />,
                )}
                {toolbarBtn(
                    editor.isActive('codeBlock'),
                    t('ui.cmdCodeBlock'),
                    () => editor.chain().focus().toggleCodeBlock().run(),
                    <Code2 className="h-3.5 w-3.5" />,
                )}
                {toolbarBtn(
                    editor.isActive('table'),
                    t('ui.cmdTable'),
                    () => editor.chain().focus().insertTable({ rows: 3, cols: 3, withHeaderRow: true }).run(),
                    <TableIcon className="h-3.5 w-3.5" />,
                )}
                {toolbarBtn(
                    false,
                    t('ui.cmdDivider'),
                    () => editor.chain().focus().setHorizontalRule().run(),
                    <Minus className="h-3.5 w-3.5" />,
                )}
                {toolbarBtn(
                    false,
                    t('ui.cmdUploadImage'),
                    () => fileInputRef.current?.click(),
                    <ImagePlus className="h-3.5 w-3.5" />,
                )}
                {enableVoice && <EditorVoiceButton editor={editor} />}
                <input ref={fileInputRef} type="file" accept="image/*" className="hidden" onChange={handleImagePick} />
            </div>
            <EditorContent editor={editor} />
        </div>
    );
}

const previewCache = new Map<string, IssuePreviewDto | null>();

function IssueKeyPreviewChip({ issueKey }: { issueKey: string }) {
    const { t } = useTranslation();
    const [open, setOpen] = useState(false);
    const [preview, setPreview] = useState<IssuePreviewDto | null | undefined>(
        previewCache.has(issueKey) ? previewCache.get(issueKey) : undefined,
    );

    const loadPreview = async () => {
        if (previewCache.has(issueKey)) {
            setPreview(previewCache.get(issueKey));
            return;
        }
        try {
            const res = await fetch(`/issues/preview/${encodeURIComponent(issueKey)}`, {
                headers: { Accept: 'application/json' },
            });
            if (res.ok) {
                const data = (await res.json()) as IssuePreviewDto;
                previewCache.set(issueKey, data);
                setPreview(data);
            } else {
                previewCache.set(issueKey, null);
                setPreview(null);
            }
        } catch {
            setPreview(null);
        }
    };

    return (
        <span
            className="relative inline-block"
            onMouseEnter={() => {
                setOpen(true);
                void loadPreview();
            }}
            onMouseLeave={() => setOpen(false)}
        >
            <Link
                href={`/browse/${issueKey}`}
                data-testid={`issue-preview-link-${issueKey}`}
                className="inline-flex items-center gap-1 rounded bg-[var(--accent-subtle)] px-1.5 py-0.5 font-mono text-xs font-semibold text-[var(--accent-fg)] hover:underline"
            >
                {issueKey}
            </Link>
            {open && preview && (
                <div
                    data-testid={`issue-preview-card-${issueKey}`}
                    className="absolute bottom-full left-0 z-50 mb-1.5 w-72 rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-3 text-left shadow-lg"
                >
                    <div className="flex items-center justify-between gap-2">
                        <span className="font-mono text-xs font-bold text-[var(--accent-fg)]">{preview.key}</span>
                        <Badge variant="outline" className="text-[10px]">
                            {preview.status.name}
                        </Badge>
                    </div>
                    <p className="mt-1 line-clamp-2 text-xs font-medium text-[var(--text-primary)]">
                        {preview.summary}
                    </p>
                    <div className="mt-2 flex items-center justify-between text-[11px] text-[var(--text-muted)]">
                        <span>
                            {preview.issue_type.name} · {preview.priority.name}
                        </span>
                        <span>{preview.assignee?.name ?? t('globalCreate.unassigned')}</span>
                    </div>
                </div>
            )}
        </span>
    );
}

const ISSUE_KEY_REGEX = /\b([A-Z][A-Z0-9]{1,9}-\d+)\b/g;

function renderTextWithIssueKeys(text: string): React.ReactNode[] {
    const parts: React.ReactNode[] = [];
    let lastIndex = 0;
    let match: RegExpExecArray | null;
    const regex = new RegExp(ISSUE_KEY_REGEX.source, 'g');
    while ((match = regex.exec(text)) !== null) {
        if (match.index > lastIndex) {
            parts.push(text.slice(lastIndex, match.index));
        }
        const key = match[1];
        parts.push(<IssueKeyPreviewChip key={`${key}-${match.index}`} issueKey={key} />);
        lastIndex = regex.lastIndex;
    }
    if (lastIndex < text.length) {
        parts.push(text.slice(lastIndex));
    }
    return parts;
}

function RenderedPageEmbed({ pageId, title }: { pageId: number; title: string }) {
    const { pageUrlFor } = useDocEditorContext();
    return <PageEmbedCard href={pageUrlFor(pageId)} title={title} />;
}

function RenderedDataTableName({ id }: { id: number | null }) {
    const { t } = useTranslation();
    return `${t('docs.createTypes.database')}${id ? ` #${id}` : ''}`;
}

function RenderedToc() {
    const { t } = useTranslation();
    const doc = useContext(RendererDocContext);
    const headings = extractHeadings(doc);
    return (
        <div className="doc-toc">
            <p className="doc-toc-title">{t('docs.editor.tableOfContents')}</p>
            <ul className="space-y-0.5">
                {headings.map((h) => (
                    <li key={h.id} style={{ paddingLeft: `${(h.level - 1) * 14}px` }} className="text-sm">
                        {h.text}
                    </li>
                ))}
            </ul>
        </div>
    );
}

const RendererDocContext = createContext<Record<string, unknown> | null>(null);

type TipTapNode = {
    type?: string;
    text?: string;
    attrs?: Record<string, unknown>;
    marks?: { type: string; attrs?: Record<string, unknown> }[];
    content?: TipTapNode[];
};

function extractPlainText(node: TipTapNode): string {
    if (typeof node.text === 'string') return node.text;
    if (!Array.isArray(node.content)) return '';
    return node.content.map(extractPlainText).join('');
}

function RenderedMermaidCard({ code }: { code: string }) {
    const { t } = useTranslation();
    const [showCode, setShowCode] = useState(false);
    const [copied, setCopied] = useState(false);

    const handleCopy = () => {
        if (!code) return;
        void navigator.clipboard?.writeText(code).then(() => {
            setCopied(true);
            window.setTimeout(() => setCopied(false), 1500);
        });
    };

    return (
        <div
            data-testid="doc-mermaid-block"
            className="my-3 overflow-hidden rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)]"
        >
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-1.5">
                <div className="flex items-center gap-1.5 text-xs font-semibold text-[var(--text-secondary)]">
                    <GitBranch className="h-3.5 w-3.5 text-[var(--accent-fg)]" />
                    <span>{t('docs.editor.mermaidBadge')}</span>
                </div>
                <div className="flex items-center gap-1">
                    <Button
                        type="button"
                        variant="ghost"
                        size="sm"
                        className="h-6 gap-1 px-2 text-[11px]"
                        onClick={() => setShowCode((v) => !v)}
                    >
                        {showCode ? <Eye className="h-3 w-3" /> : <Code2 className="h-3 w-3" />}
                        {showCode ? t('docs.editor.mermaidViewPreview') : t('docs.editor.mermaidViewCode')}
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
            {showCode ? (
                <div className="bg-[var(--bg-canvas)] p-2.5">
                    <pre className="m-0 overflow-x-auto bg-transparent p-1 font-mono text-xs leading-relaxed text-[var(--text-primary)]">
                        <code>{code}</code>
                    </pre>
                </div>
            ) : (
                <div className="p-3">
                    <MermaidDiagramView code={code} />
                </div>
            )}
        </div>
    );
}

function RenderedTabsBlock({ node }: { node: TipTapNode }) {
    const panels = (node.content ?? []).filter((c) => c.type === 'tabPanel');
    const initialIdx = Math.max(0, Math.min(Math.max(0, panels.length - 1), Number(node.attrs?.active_tab ?? 0) || 0));
    const [activeIdx, setActiveIdx] = useState(initialIdx);

    if (panels.length === 0) return null;
    const safeIdx = Math.max(0, Math.min(panels.length - 1, activeIdx));
    const activePanel = panels[safeIdx];

    return (
        <div
            data-testid="doc-tabs-block"
            data-active-tab={safeIdx}
            className="tabs-block my-3 overflow-hidden rounded-lg border border-[var(--border-default)] bg-[var(--bg-canvas)]"
        >
            <div className="flex flex-wrap items-center gap-1 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 pt-1.5">
                <div role="tablist" className="flex min-w-0 flex-1 flex-wrap items-center gap-1">
                    {panels.map((panel, idx) => {
                        const title =
                            typeof panel.attrs?.title === 'string' && panel.attrs.title.trim()
                                ? panel.attrs.title
                                : 'Tab';
                        const language =
                            typeof panel.attrs?.language === 'string' && panel.attrs.language
                                ? panel.attrs.language
                                : null;
                        const selected = idx === safeIdx;
                        return (
                            <button
                                key={idx}
                                type="button"
                                role="tab"
                                aria-selected={selected}
                                onClick={() => setActiveIdx(idx)}
                                className={`inline-flex cursor-pointer items-center gap-1.5 rounded-t-md border-b-2 px-3 py-1.5 text-xs font-medium transition-colors ${
                                    selected
                                        ? 'border-[var(--accent-primary)] bg-[var(--bg-canvas)] text-[var(--accent-fg)]'
                                        : 'border-transparent text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]'
                                }`}
                            >
                                <span className="max-w-[10rem] truncate">{title}</span>
                                {language && (
                                    <span className="rounded bg-[var(--bg-subtle)] px-1 py-0.2 font-mono text-[10px] text-[var(--text-muted)]">
                                        {language}
                                    </span>
                                )}
                            </button>
                        );
                    })}
                </div>
            </div>
            <div className="tab-panel p-3" data-testid="doc-tab-panel" data-tab-index={safeIdx}>
                {activePanel.content?.map((child, i) => renderNode(child, i))}
            </div>
        </div>
    );
}

function renderNode(node: TipTapNode, idx: number): React.ReactNode {
    const children = node.content?.map((child, i) => renderNode(child, i));

    switch (node.type) {
        case 'doc':
            return <div className="tiptap-prose space-y-2 text-sm leading-relaxed">{children}</div>;
        case 'paragraph':
            return <p key={idx}>{children && children.length > 0 ? children : <br />}</p>;
        case 'heading': {
            const level = Number(node.attrs?.level ?? 1);
            if (level === 1)
                return (
                    <h1 key={idx} className="text-[1.375rem] leading-snug font-bold">
                        {children}
                    </h1>
                );
            if (level === 2)
                return (
                    <h2 key={idx} className="text-lg leading-snug font-bold">
                        {children}
                    </h2>
                );
            return (
                <h3 key={idx} className="text-base leading-snug font-semibold">
                    {children}
                </h3>
            );
        }
        case 'bulletList':
            return (
                <ul key={idx} className="list-disc pl-5 space-y-1">
                    {children}
                </ul>
            );
        case 'orderedList':
            return (
                <ol key={idx} className="list-decimal pl-5 space-y-1">
                    {children}
                </ol>
            );
        case 'listItem':
            return <li key={idx}>{children}</li>;
        case 'taskList':
            return (
                <ul key={idx} className="space-y-1">
                    {children}
                </ul>
            );
        case 'taskItem': {
            const checked = Boolean(node.attrs?.checked);
            const assigneeLabel =
                typeof node.attrs?.assignee_label === 'string' && node.attrs.assignee_label.trim()
                    ? node.attrs.assignee_label.trim()
                    : null;
            const dueDate =
                typeof node.attrs?.due_date === 'string' && isValidIsoDate(node.attrs.due_date)
                    ? node.attrs.due_date
                    : null;
            return (
                <li key={idx} className="flex items-start gap-2">
                    <input type="checkbox" checked={checked} readOnly className="mt-1 accent-[var(--accent-primary)]" />
                    <div className="min-w-0 flex-1">
                        <div className={checked ? 'line-through text-[var(--text-muted)]' : ''}>{children}</div>
                        {(assigneeLabel || dueDate) && (
                            <div className="mt-0.5 flex flex-wrap items-center gap-1.5 text-[11px]">
                                {assigneeLabel && (
                                    <span className="inline-flex items-center rounded bg-[var(--accent-subtle)] px-1.5 py-0.5 text-[10px] font-medium text-[var(--accent-fg)]">
                                        @{assigneeLabel}
                                    </span>
                                )}
                                {dueDate && <DateInlinePill date={dueDate} />}
                            </div>
                        )}
                    </div>
                </li>
            );
        }
        case 'blockquote':
            return (
                <blockquote
                    key={idx}
                    className="border-l-2 border-[var(--border-default)] pl-3 italic text-[var(--text-secondary)]"
                >
                    {children}
                </blockquote>
            );
        case 'drawioBlock':
            return <RenderedDrawioBlock key={idx} attrs={node.attrs} />;
        case 'mermaidBlock': {
            const code = typeof node.attrs?.code === 'string' ? node.attrs.code : '';
            return <RenderedMermaidCard key={idx} code={code} />;
        }
        case 'codeBlock': {
            const code = extractPlainText(node);
            const language =
                typeof node.attrs?.language === 'string' && node.attrs.language ? node.attrs.language : null;
            const filename =
                typeof node.attrs?.filename === 'string' && node.attrs.filename ? node.attrs.filename : null;
            const showLineNumbers = Boolean(node.attrs?.show_line_numbers);
            const wordWrap = Boolean(node.attrs?.word_wrap);
            return (
                <CodeBlockEnhancedCard
                    key={idx}
                    code={code}
                    language={language}
                    filename={filename}
                    showLineNumbers={showLineNumbers}
                    wordWrap={wordWrap}
                />
            );
        }
        case 'layoutColumns': {
            const cols = normalizeColumnsCount(node.attrs?.columns);
            return (
                <div
                    key={idx}
                    data-testid="doc-layout-columns"
                    data-layout-columns="true"
                    data-columns={cols}
                    className={`layout-columns my-3 ${layoutColumnsGridClass(cols)}`}
                >
                    {children}
                </div>
            );
        }
        case 'layoutColumn':
            return (
                <div
                    key={idx}
                    data-layout-column="true"
                    className="layout-column min-w-0 rounded-md border border-dashed border-[var(--border-subtle)] bg-[var(--bg-canvas)]/70 p-2.5"
                >
                    {children}
                </div>
            );
        case 'tabsBlock':
            return <RenderedTabsBlock key={idx} node={node} />;
        case 'tabPanel':
            return (
                <div key={idx} className="tab-panel">
                    {children}
                </div>
            );
        case 'horizontalRule':
            return <hr key={idx} className="border-[var(--border-default)] my-2" />;
        case 'table':
            return (
                <div key={idx} className="overflow-x-auto">
                    <table className="w-full border-collapse border border-[var(--border-default)] text-xs">
                        <tbody>{children}</tbody>
                    </table>
                </div>
            );
        case 'tableRow':
            return <tr key={idx}>{children}</tr>;
        case 'tableHeader':
            return (
                <th
                    key={idx}
                    className="border border-[var(--border-default)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-left font-semibold"
                >
                    {children}
                </th>
            );
        case 'tableCell':
            return (
                <td key={idx} className="border border-[var(--border-default)] px-2.5 py-1.5">
                    {children}
                </td>
            );
        case 'image': {
            const src = typeof node.attrs?.src === 'string' ? node.attrs.src : '';
            const alt = typeof node.attrs?.alt === 'string' ? node.attrs.alt : '';
            return src && isSafeUrl(src) ? (
                <img
                    key={idx}
                    src={src}
                    alt={alt}
                    className="max-h-80 rounded-md border border-[var(--border-default)]"
                />
            ) : null;
        }
        case 'smartLink': {
            const url = typeof node.attrs?.url === 'string' ? node.attrs.url : '';
            if (!url || !isSafeUrl(url)) return null;
            return (
                <SmartLinkCard
                    key={idx}
                    url={url}
                    kind={typeof node.attrs?.kind === 'string' ? node.attrs.kind : 'generic'}
                    title={typeof node.attrs?.title === 'string' ? node.attrs.title : null}
                    description={typeof node.attrs?.description === 'string' ? node.attrs.description : null}
                    siteName={typeof node.attrs?.site_name === 'string' ? node.attrs.site_name : null}
                    providerLabel={typeof node.attrs?.provider_label === 'string' ? node.attrs.provider_label : null}
                />
            );
        }
        case 'mention': {
            const label =
                typeof node.attrs?.label === 'string'
                    ? node.attrs.label
                    : typeof node.attrs?.id === 'string' || typeof node.attrs?.id === 'number'
                      ? String(node.attrs.id)
                      : '';
            const kind = typeof node.attrs?.type === 'string' ? node.attrs.type : 'user';
            return (
                <span
                    key={idx}
                    className={`inline-flex items-center rounded px-1.5 py-0.5 text-xs font-medium ${
                        kind === 'team'
                            ? 'bg-[#EAE6FF] text-[#403294] dark:bg-[#2E254D] dark:text-[#C0B6F2]'
                            : 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                    }`}
                >
                    @{label}
                </span>
            );
        }
        case 'hardBreak':
            return <br key={idx} />;
        case 'callout': {
            const tone = normalizeTone(node.attrs?.tone);
            const icon = typeof node.attrs?.icon === 'string' && node.attrs.icon ? node.attrs.icon : '💡';
            return (
                <div key={idx} className={`doc-callout doc-callout-${tone}`} data-callout-tone={tone}>
                    <div className="doc-callout-icon">
                        <span className="flex h-7 w-7 items-center justify-center text-base">{icon}</span>
                    </div>
                    <div className="doc-callout-body">{children}</div>
                </div>
            );
        }
        case 'toggleBlock': {
            const title = typeof node.attrs?.title === 'string' ? node.attrs.title : '';
            return (
                <details key={idx} className="doc-toggle" open={node.attrs?.open !== false}>
                    <summary className="doc-toggle-header cursor-pointer text-sm font-semibold">{title}</summary>
                    <div className="doc-toggle-body">{children}</div>
                </details>
            );
        }
        case 'tocBlock':
            return <RenderedToc key={idx} />;
        case 'issueEmbed': {
            const key = typeof node.attrs?.issue_key === 'string' ? node.attrs.issue_key : '';
            return key ? <LiveIssueEmbed key={idx} issueKey={key} /> : null;
        }
        case 'pageEmbed': {
            const pageId = Number(node.attrs?.page_id);
            if (!pageId) return null;
            return (
                <RenderedPageEmbed
                    key={idx}
                    pageId={pageId}
                    title={typeof node.attrs?.title === 'string' ? node.attrs.title : ''}
                />
            );
        }
        case 'mediaEmbed':
            return (
                <MediaEmbedBlock
                    key={idx}
                    src={typeof node.attrs?.src === 'string' ? node.attrs.src : ''}
                    kind={typeof node.attrs?.kind === 'string' ? node.attrs.kind : 'file'}
                    filename={typeof node.attrs?.filename === 'string' ? node.attrs.filename : ''}
                />
            );
        case 'statusBadge':
            return (
                <StatusBadgePill
                    key={idx}
                    label={typeof node.attrs?.label === 'string' ? node.attrs.label : ''}
                    color={normalizeBadgeColor(node.attrs?.color)}
                />
            );
        case 'dateInline': {
            const date = typeof node.attrs?.date === 'string' ? node.attrs.date : '';
            return date && isValidIsoDate(date) ? <DateInlinePill key={idx} date={date} /> : null;
        }
        case 'anchor': {
            const id = typeof node.attrs?.id === 'string' ? node.attrs.id : 'section';
            return <AnchorBadge key={idx} id={id} />;
        }
        case 'excerpt': {
            if (node.attrs?.hidden === true) return null;
            const name = typeof node.attrs?.name === 'string' ? node.attrs.name.trim() : '';
            return (
                <div
                    key={idx}
                    data-testid="doc-excerpt"
                    data-excerpt="true"
                    data-name={name || undefined}
                    className="doc-excerpt my-3 rounded-lg border border-[var(--accent-primary)]/35 bg-[var(--accent-subtle)]/20 px-3.5 py-2.5"
                >
                    {name && <div className="mb-1.5 text-[11px] font-semibold text-[var(--accent-fg)]">{name}</div>}
                    <div className="min-w-0 [&>*:first-child]:mt-0 [&>*:last-child]:mb-0">{children}</div>
                </div>
            );
        }
        case 'excerptInclude': {
            const pageId =
                typeof node.attrs?.page_id === 'number' && node.attrs.page_id > 0 ? node.attrs.page_id : null;
            const excerptName = typeof node.attrs?.excerpt_name === 'string' ? node.attrs.excerpt_name : null;
            const showPanel = node.attrs?.show_panel !== false;
            return <ExcerptIncludeCard key={idx} pageId={pageId} excerptName={excerptName} showPanel={showPanel} />;
        }
        case 'contentByLabel': {
            const labels = Array.isArray(node.attrs?.labels)
                ? node.attrs.labels.filter((l): l is string => typeof l === 'string')
                : [];
            const scope: ContentByLabelScope =
                node.attrs?.scope === 'all' || node.attrs?.scope === 'subtree' ? node.attrs.scope : 'space';
            const parentPageId =
                typeof node.attrs?.parent_page_id === 'number' && node.attrs.parent_page_id > 0
                    ? node.attrs.parent_page_id
                    : null;
            const limit = Math.min(50, Math.max(1, Number(node.attrs?.limit ?? 20) || 20));
            const showExcerpt = Boolean(node.attrs?.show_excerpt);
            return (
                <ContentByLabelCard
                    key={idx}
                    labels={labels}
                    scope={scope}
                    parentPageId={parentPageId}
                    limit={limit}
                    showExcerpt={showExcerpt}
                />
            );
        }
        case 'pagePropertiesReport': {
            const labels = Array.isArray(node.attrs?.labels)
                ? node.attrs.labels.filter((l): l is string => typeof l === 'string')
                : [];
            const columns = Array.isArray(node.attrs?.columns)
                ? node.attrs.columns.filter((c): c is string => typeof c === 'string')
                : [];
            const parentPageId =
                typeof node.attrs?.parent_page_id === 'number' && node.attrs.parent_page_id > 0
                    ? node.attrs.parent_page_id
                    : null;
            const limit = Math.min(50, Math.max(1, Number(node.attrs?.limit ?? 20) || 20));
            return (
                <PagePropertiesReportCard
                    key={idx}
                    labels={labels}
                    parentPageId={parentPageId}
                    columns={columns}
                    limit={limit}
                />
            );
        }
        case 'inlineTasksReport': {
            const scope: InlineTaskScope =
                node.attrs?.scope === 'all' || node.attrs?.scope === 'page' || node.attrs?.scope === 'mine'
                    ? node.attrs.scope
                    : 'space';
            const status: InlineTaskStatus =
                node.attrs?.status === 'completed' || node.attrs?.status === 'all' ? node.attrs.status : 'pending';
            const assigneeId =
                typeof node.attrs?.assignee_id === 'number' && node.attrs.assignee_id > 0
                    ? node.attrs.assignee_id
                    : null;
            const limit = Math.min(100, Math.max(1, Number(node.attrs?.limit ?? 50) || 50));
            return (
                <InlineTasksReportCard key={idx} scope={scope} status={status} assigneeId={assigneeId} limit={limit} />
            );
        }
        case 'mathInline':
            return <MathInlinePill key={idx} latex={typeof node.attrs?.latex === 'string' ? node.attrs.latex : ''} />;
        case 'mathBlock':
            return <MathBlockCard key={idx} latex={typeof node.attrs?.latex === 'string' ? node.attrs.latex : ''} />;
        case 'footnoteReference':
            return <FootnoteReferencePill key={idx} id={typeof node.attrs?.id === 'string' ? node.attrs.id : '1'} />;
        case 'footnoteDefinition': {
            const fnId = typeof node.attrs?.id === 'string' ? node.attrs.id : '1';
            return (
                <FootnoteDefinitionCard key={idx} id={fnId}>
                    {children}
                </FootnoteDefinitionCard>
            );
        }
        case 'jqlIssuesBlock': {
            const jql = typeof node.attrs?.jql === 'string' ? node.attrs.jql : undefined;
            const savedFilterId = typeof node.attrs?.saved_filter_id === 'number' ? node.attrs.saved_filter_id : null;
            const savedFilterName =
                typeof node.attrs?.saved_filter_name === 'string' ? node.attrs.saved_filter_name : undefined;
            const columns = Array.isArray(node.attrs?.columns)
                ? node.attrs.columns.filter((c): c is string => typeof c === 'string')
                : undefined;
            const limit = typeof node.attrs?.limit === 'number' ? node.attrs.limit : 25;
            return (
                <EmbeddedJqlTable
                    key={idx}
                    jql={jql}
                    savedFilterId={savedFilterId}
                    savedFilterName={savedFilterName}
                    columns={columns}
                    limit={limit}
                />
            );
        }
        case 'inlineDatabase': {
            const dbId = typeof node.attrs?.database_id === 'number' ? node.attrs.database_id : null;
            return (
                <div
                    key={idx}
                    data-testid="doc-inline-database"
                    className="inline-database my-3 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] px-3.5 py-2.5 text-xs text-[var(--text-secondary)]"
                >
                    <RenderedDataTableName id={dbId} />
                </div>
            );
        }
        case 'syncedBlock': {
            const restricted = Boolean(node.attrs?.restricted);
            return (
                <div
                    key={idx}
                    data-testid="doc-synced-block"
                    data-restricted={restricted ? 'true' : 'false'}
                    className="synced-block my-3 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)]/50 px-3.5 py-2.5"
                >
                    {restricted ? (
                        <span className="text-xs text-[var(--text-muted)]">[Restricted Block]</span>
                    ) : (
                        children
                    )}
                </div>
            );
        }
        case 'openApiBlock': {
            const title = typeof node.attrs?.title === 'string' && node.attrs.title ? node.attrs.title : 'OpenAPI Spec';
            return (
                <div
                    key={idx}
                    data-testid="doc-openapi-block"
                    className="openapi-block my-3 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] px-3.5 py-2.5 text-xs font-medium text-[var(--text-secondary)]"
                >
                    {title}
                </div>
            );
        }
        case 'text': {
            let content: React.ReactNode = renderTextWithIssueKeys(node.text ?? '');
            for (const mark of node.marks ?? []) {
                if (mark.type === 'bold') content = <strong>{content}</strong>;
                else if (mark.type === 'italic') content = <em>{content}</em>;
                else if (mark.type === 'strike') content = <s>{content}</s>;
                else if (mark.type === 'underline') content = <u>{content}</u>;
                else if (mark.type === 'subscript') content = <sub>{content}</sub>;
                else if (mark.type === 'superscript') content = <sup>{content}</sup>;
                else if (mark.type === 'textStyle') {
                    const color =
                        typeof mark.attrs?.color === 'string' && isSafeCssColor(mark.attrs.color)
                            ? mark.attrs.color.trim()
                            : null;
                    if (color) content = <span style={{ color }}>{content}</span>;
                } else if (mark.type === 'highlight') {
                    const color =
                        typeof mark.attrs?.color === 'string' && isSafeCssColor(mark.attrs.color)
                            ? mark.attrs.color.trim()
                            : null;
                    content = (
                        <mark
                            className={
                                color
                                    ? 'rounded px-0.5'
                                    : 'rounded bg-[#fff0b3] px-0.5 dark:bg-[#533f04] dark:text-[#f5cd47]'
                            }
                            style={color ? { backgroundColor: color } : undefined}
                        >
                            {content}
                        </mark>
                    );
                } else if (mark.type === 'link') {
                    const href = typeof mark.attrs?.href === 'string' ? mark.attrs.href : '';
                    if (href && isSafeUrl(href)) {
                        content = (
                            <a
                                href={href}
                                target="_blank"
                                rel="noreferrer"
                                className="text-[var(--accent-fg)] underline"
                            >
                                {content}
                            </a>
                        );
                    }
                } else if (mark.type === 'code') {
                    content = (
                        <code className="rounded bg-[var(--bg-subtle)] px-1 py-0.5 font-mono text-xs">{content}</code>
                    );
                } else if (mark.type === 'commentHighlight') {
                    const anchorId = typeof mark.attrs?.anchorId === 'string' ? mark.attrs.anchorId : undefined;
                    content = (
                        <span className="doc-comment-highlight" data-anchor-id={anchorId}>
                            {content}
                        </span>
                    );
                } else if (mark.type === 'suggestionInsert') {
                    content = (
                        <ins className="doc-suggestion-insert suggestion-insert" data-suggestion-insert="true">
                            {content}
                        </ins>
                    );
                } else if (mark.type === 'suggestionDelete') {
                    content = (
                        <del className="doc-suggestion-delete suggestion-delete" data-suggestion-delete="true">
                            {content}
                        </del>
                    );
                }
            }
            return <span key={idx}>{content}</span>;
        }
        default:
            return <div key={idx}>{children}</div>;
    }
}

export function TipTapRenderer({
    doc,
    fallbackText,
}: {
    doc: Record<string, unknown> | null;
    fallbackText?: string | null;
}) {
    if (!doc) {
        if (!fallbackText) return null;
        return <p className="text-sm whitespace-pre-wrap">{renderTextWithIssueKeys(fallbackText)}</p>;
    }
    return <RendererDocContext.Provider value={doc}>{renderNode(doc as TipTapNode, 0)}</RendererDocContext.Provider>;
}
