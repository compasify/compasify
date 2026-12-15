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
import { common, createLowlight } from 'lowlight';
import {
    Activity,
    AlertTriangle,
    Bold,
    BookOpen,
    CheckSquare,
    Code2,
    ExternalLink,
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
    Minus,
    Quote,
    Strikethrough,
    Table as TableIcon,
    Users,
} from 'lucide-react';
import { createContext, forwardRef, useContext, useEffect, useImperativeHandle, useRef, useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { type TranslationKey, useTranslation } from '@/i18n';
import { extractHeadings } from '@/lib/docsApi';
import { buildUploadHeaders } from '@/lib/http';
import { normalizeDocContent } from '@/lib/markdownAst';
import { normalizeTone } from './extensions/CalloutNode';
import { useDocEditorContext } from './extensions/DocEditorContext';
import { FootnoteDefinitionNode, FootnoteReferenceNode, FootnoteReferencePill } from './extensions/FootnoteNodes';
import { LiveIssueEmbed } from './extensions/IssueEmbedNode';
import { MathBlockCard, MathBlockNode, MathInlineNode, MathInlinePill } from './extensions/MathNodes';
import { MediaEmbedBlock } from './extensions/MediaEmbedNode';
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
    command: (editor: Editor, range: { from: number; to: number }) => void;
};

export const SLASH_ITEMS: SlashItem[] = [
    {
        titleKey: 'ui.cmdHeading1',
        descriptionKey: 'ui.cmdHeading1Desc',
        command: (editor, range) => editor.chain().focus().deleteRange(range).setHeading({ level: 1 }).run(),
    },
    {
        titleKey: 'ui.cmdHeading2',
        descriptionKey: 'ui.cmdHeading2Desc',
        command: (editor, range) => editor.chain().focus().deleteRange(range).setHeading({ level: 2 }).run(),
    },
    {
        titleKey: 'ui.cmdBulletList',
        descriptionKey: 'ui.cmdBulletListDesc',
        command: (editor, range) => editor.chain().focus().deleteRange(range).toggleBulletList().run(),
    },
    {
        titleKey: 'ui.cmdChecklist',
        descriptionKey: 'ui.cmdChecklistDesc',
        command: (editor, range) => editor.chain().focus().deleteRange(range).toggleTaskList().run(),
    },
    {
        titleKey: 'ui.cmdCodeBlock',
        descriptionKey: 'ui.cmdCodeBlockDesc',
        command: (editor, range) => editor.chain().focus().deleteRange(range).toggleCodeBlock().run(),
    },
    {
        titleKey: 'ui.cmdTable',
        descriptionKey: 'ui.cmdTableDesc',
        command: (editor, range) =>
            editor.chain().focus().deleteRange(range).insertTable({ rows: 3, cols: 3, withHeaderRow: true }).run(),
    },
    {
        titleKey: 'ui.cmdBlockquote',
        descriptionKey: 'ui.cmdBlockquoteDesc',
        command: (editor, range) => editor.chain().focus().deleteRange(range).toggleBlockquote().run(),
    },
    {
        titleKey: 'ui.cmdDivider',
        descriptionKey: 'ui.cmdDividerDesc',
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
            if (event.key === 'Enter') {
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

    const selectItem = (index: number) => {
        const item = props.items[index];
        if (!item) return;
        props.command(item);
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
                selectItem(selectedIndex);
                return true;
            }
            return false;
        },
    }));

    return (
        <div
            data-testid="slash-command-menu"
            className="z-50 max-h-80 w-64 overflow-y-auto rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-1 shadow-lg"
        >
            {props.items.length === 0 ? (
                <div className="px-2.5 py-2 text-xs text-[var(--text-muted)]">{t('ui.noMatchingCommand')}</div>
            ) : (
                props.items.map((item, idx) => (
                    <button
                        key={item.id ?? item.titleKey}
                        type="button"
                        onClick={() => selectItem(idx)}
                        className={`flex w-full flex-col rounded-md px-2.5 py-1.5 text-left text-xs cursor-pointer ${
                            idx === selectedIndex
                                ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                : 'text-[var(--text-primary)] hover:bg-[var(--bg-hover)]'
                        }`}
                    >
                        <span className="font-semibold">{t(item.titleKey)}</span>
                        <span className="text-[10px] text-[var(--text-muted)]">{t(item.descriptionKey)}</span>
                    </button>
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
            container.style.top = `${Math.min(rect.bottom + 6, window.innerHeight - 260)}px`;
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
        const getTranslate = this.options.getTranslate;
        const getItems = this.options.getItems;
        return [
            Suggestion<SlashItem>({
                editor: this.editor,
                char: '/',
                startOfLine: false,
                items: ({ query }) => {
                    const q = query.trim().toLowerCase();
                    const translate = getTranslate();
                    return getItems().filter(
                        (item) =>
                            translate(item.titleKey).toLowerCase().includes(q) ||
                            translate(item.descriptionKey).toLowerCase().includes(q),
                    );
                },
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

async function uploadEditorImage(file: File): Promise<string | null> {
    const formData = new FormData();
    formData.append('image', file);
    const res = await fetch('/uploads/editor-images', {
        method: 'POST',
        headers: buildUploadHeaders(),
        body: formData,
    });
    if (!res.ok) return null;
    const data = (await res.json()) as { url?: string };
    return data.url ?? null;
}

export function TipTapEditor({
    value,
    onChange,
    placeholder,
    minHeight = '140px',
    testId,
}: {
    value: Record<string, unknown> | null;
    onChange: (doc: Record<string, unknown>) => void;
    placeholder?: string;
    minHeight?: string;
    testId?: string;
}) {
    const { t } = useTranslation();
    const tRef = useRef(t);
    tRef.current = t;
    const effectivePlaceholder = placeholder ?? t('issues.descriptionPlaceholder');
    const fileInputRef = useRef<HTMLInputElement>(null);
    const editorRef = useRef<Editor | null>(null);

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
        ],
        content: normalizeDocContent(value),
        onUpdate: ({ editor: ed }) => {
            onChange(ed.getJSON() as Record<string, unknown>);
        },
        editorProps: {
            attributes: {
                class: 'tiptap-prose focus:outline-none px-3 py-2.5 text-sm leading-relaxed',
                style: `min-height: ${minHeight}`,
            },
            handlePaste: (_view, event) => {
                const items = event.clipboardData?.items;
                if (items) {
                    for (const item of Array.from(items)) {
                        if (item.type.startsWith('image/')) {
                            const file = item.getAsFile();
                            if (file) {
                                event.preventDefault();
                                void uploadEditorImage(file).then((url) => {
                                    if (url && editorRef.current) {
                                        editorRef.current.chain().focus().setImage({ src: url }).run();
                                    }
                                });
                                return true;
                            }
                        }
                    }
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
                const files = event.dataTransfer?.files;
                if (!files || files.length === 0) return false;
                const imageFile = Array.from(files).find((f) => f.type.startsWith('image/'));
                if (!imageFile) return false;
                event.preventDefault();
                void uploadEditorImage(imageFile).then((url) => {
                    if (url && editorRef.current) {
                        editorRef.current.chain().focus().setImage({ src: url }).run();
                    }
                });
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
        const url = await uploadEditorImage(file);
        if (url) {
            editor.chain().focus().setImage({ src: url }).run();
        }
        e.target.value = '';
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
            <div className="flex flex-wrap items-center gap-0.5 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 py-1">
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
                <input ref={fileInputRef} type="file" accept="image/*" className="hidden" onChange={handleImagePick} />
                <span className="ml-auto hidden pr-1 text-[10px] text-[var(--text-muted)] sm:inline">
                    {t('ui.editorHint')}
                </span>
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
                    <h1 key={idx} className="text-lg font-bold">
                        {children}
                    </h1>
                );
            if (level === 2)
                return (
                    <h2 key={idx} className="text-base font-bold">
                        {children}
                    </h2>
                );
            return (
                <h3 key={idx} className="text-sm font-bold">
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
            return (
                <li key={idx} className="flex items-start gap-2">
                    <input type="checkbox" checked={checked} readOnly className="mt-1 accent-[var(--accent-primary)]" />
                    <div className={checked ? 'line-through text-[var(--text-muted)]' : ''}>{children}</div>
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
        case 'codeBlock':
            return (
                <pre key={idx} className="overflow-x-auto rounded-md bg-[var(--bg-subtle)] p-3 font-mono text-xs">
                    <code>{children}</code>
                </pre>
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
            return src ? (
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
            if (!url) return null;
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
        case 'mathInline':
            return <MathInlinePill key={idx} latex={typeof node.attrs?.latex === 'string' ? node.attrs.latex : ''} />;
        case 'mathBlock':
            return <MathBlockCard key={idx} latex={typeof node.attrs?.latex === 'string' ? node.attrs.latex : ''} />;
        case 'footnoteReference':
            return <FootnoteReferencePill key={idx} id={typeof node.attrs?.id === 'string' ? node.attrs.id : '1'} />;
        case 'footnoteDefinition': {
            const fnId = typeof node.attrs?.id === 'string' ? node.attrs.id : '1';
            return (
                <div
                    key={idx}
                    id={`fn-${fnId}`}
                    className="my-1.5 flex items-start gap-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2 text-xs"
                >
                    <span className="rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 font-mono text-[11px] font-semibold text-[var(--accent-fg)]">
                        [{fnId}]
                    </span>
                    <div className="min-w-0 flex-1">{children}</div>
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
                else if (mark.type === 'link') {
                    const href = typeof mark.attrs?.href === 'string' ? mark.attrs.href : '';
                    if (href) {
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
