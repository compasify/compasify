import { Extension } from '@tiptap/core';
import Placeholder from '@tiptap/extension-placeholder';
import { EditorContent, useEditor, useEditorState } from '@tiptap/react';
import StarterKit from '@tiptap/starter-kit';
import {
    AtSign,
    Bold,
    Code,
    Italic,
    List,
    ListOrdered,
    Loader2,
    Paperclip,
    Quote,
    SendHorizontal,
    Smile,
    SquareCode,
    Strikethrough,
    X,
} from 'lucide-react';
import { type ReactNode, useEffect, useRef, useState } from 'react';
import { toast } from 'sonner';
import { CustomMention, mentionSuggestion } from '@/components/editor/TipTapEditor';
import { uploadFile } from '@/components/issues/uploadFile';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';
import type { ChatFile, ChatNode, ChatPerson } from '@/lib/chat/types';
import { formatBytes } from '@/lib/docsApi';
import { apiRequest } from '@/lib/http';
import { cn } from '@/lib/utils';
import { readDraft, saveDraft } from './drafts';
import { EmojiPicker } from './EmojiPicker';

const MAX_FILES = 10;

interface Upload {
    key: string;
    name: string;
    size: number;
    /** Missing while the file is on its way. */
    file: ChatFile | null;
}

/**
 * Enter sends, except inside a list or a code block. The priority puts it before the editor's own
 * Enter and after the mention list, which uses Enter to choose.
 */
const SendKeys = Extension.create<{ send: () => void; cancel: () => boolean; editLast: () => boolean }>({
    name: 'chatSendKeys',
    priority: 100.5,
    addOptions() {
        return { send: () => {}, cancel: () => false, editLast: () => false };
    },
    addKeyboardShortcuts() {
        return {
            Enter: ({ editor }) => {
                // Vietnamese and other input methods use Enter to finish a word.
                if (editor.view.composing) return false;
                if (editor.isActive('listItem') || editor.isActive('codeBlock')) return false;
                this.options.send();
                return true;
            },
            'Mod-Enter': () => {
                this.options.send();
                return true;
            },
            Escape: () => this.options.cancel(),
            ArrowUp: ({ editor }) => editor.isEmpty && this.options.editLast(),
        };
    },
});

export function ChatComposer({
    me,
    conversationId,
    place,
    initial,
    label,
    allowFiles = true,
    autoFocus = false,
    busy = false,
    onSend,
    onTyping,
    onCancel,
    onEditLast,
}: {
    me: number;
    conversationId: number;
    /** Names the draft kept in this browser; without it nothing is kept. */
    place?: string;
    initial?: ChatNode | null;
    label: string;
    allowFiles?: boolean;
    autoFocus?: boolean;
    busy?: boolean;
    onSend: (body: ChatNode, files: ChatFile[]) => void;
    onTyping?: () => void;
    onCancel?: () => void;
    onEditLast?: () => boolean;
}) {
    const { t } = useTranslation();
    const [uploads, setUploads] = useState<Upload[]>([]);
    const [dragging, setDragging] = useState(false);
    const input = useRef<HTMLInputElement>(null);
    const latest = useRef({
        send: () => {},
        addFiles: (() => {}) as (files: File[]) => void,
        onTyping,
        onCancel,
        onEditLast,
    });

    const editor = useEditor({
        extensions: [
            StarterKit.configure({
                heading: false,
                horizontalRule: false,
                underline: false,
                link: { openOnClick: false, defaultProtocol: 'https' },
            }),
            Placeholder.configure({ placeholder: label }),
            CustomMention.configure({
                HTMLAttributes: { class: 'tiptap-mention' },
                suggestion: {
                    ...mentionSuggestion,
                    items: async ({ query }) => {
                        const res = await apiRequest<{ people: ChatPerson[] }>(
                            `/chat/people?conversation_id=${conversationId}&q=${encodeURIComponent(query)}`,
                        );
                        return (res.data?.people ?? []).slice(0, 6).map((person) => ({
                            id: `user:${person.id}`,
                            label: person.name,
                            type: 'user' as const,
                            subtitle: person.job_title ?? '',
                        }));
                    },
                },
            }),
            SendKeys.configure({
                send: () => latest.current.send(),
                cancel: () => {
                    latest.current.onCancel?.();
                    return latest.current.onCancel !== undefined;
                },
                editLast: () => latest.current.onEditLast?.() ?? false,
            }),
        ],
        content: initial ?? (place ? readDraft(me, place) : null),
        autofocus: autoFocus ? 'end' : false,
        editorProps: {
            attributes: {
                class: 'tiptap-prose max-h-60 min-h-10 overflow-y-auto px-3 py-2 text-sm focus:outline-none',
                'aria-label': label,
                role: 'textbox',
                'aria-multiline': 'true',
            },
            handlePaste: (_, event) => {
                const files = [...(event.clipboardData?.files ?? [])];
                if (files.length === 0) return false;
                latest.current.addFiles(files);
                return true;
            },
            // Files are taken by the whole box below.
            handleDrop: (_, event) => (event.dataTransfer?.files.length ?? 0) > 0,
        },
        onUpdate: ({ editor: changed }) => {
            if (place) saveDraft(me, place, changed.isEmpty ? null : (changed.getJSON() as ChatNode));
            if (!changed.isEmpty) latest.current.onTyping?.();
        },
    });

    const active = useEditorState({
        editor,
        selector: ({ editor: now }) => ({
            empty: now.isEmpty,
            bold: now.isActive('bold'),
            italic: now.isActive('italic'),
            strike: now.isActive('strike'),
            code: now.isActive('code'),
            bulletList: now.isActive('bulletList'),
            orderedList: now.isActive('orderedList'),
            blockquote: now.isActive('blockquote'),
            codeBlock: now.isActive('codeBlock'),
        }),
    });

    const uploading = uploads.some((upload) => !upload.file);
    const canSend = !busy && !uploading && (!active.empty || uploads.length > 0);

    async function addFiles(files: File[]) {
        if (!allowFiles) return;
        if (uploads.length + files.length > MAX_FILES) {
            toast.error(t('chat.tooManyFiles', { count: MAX_FILES }));
            return;
        }
        const added = files.map((file) => ({
            file,
            upload: {
                key: crypto.randomUUID?.() ?? `${file.name}-${Math.random()}`,
                name: file.name,
                size: file.size,
                file: null,
            },
        }));
        setUploads((now) => [...now, ...added.map(({ upload }) => upload)]);
        // One after another, because a message shows its files in the order they arrived.
        for (const { file, upload } of added) {
            const result = await uploadFile({ url: `/chat/${conversationId}/attachments`, field: 'file', file, t });
            if (!result.ok) toast.error(`${file.name}: ${result.reason}`);
            setUploads((now) =>
                result.ok
                    ? now.map((one) =>
                          one.key === upload.key ? { ...one, file: result.data as unknown as ChatFile } : one,
                      )
                    : now.filter((one) => one.key !== upload.key),
            );
        }
    }

    function send() {
        if (!canSend) return;
        onSend(
            editor.getJSON() as ChatNode,
            uploads.flatMap((upload) => (upload.file ? [upload.file] : [])),
        );
        if (place) {
            editor.commands.clearContent();
            saveDraft(me, place, null);
            setUploads([]);
        }
    }

    useEffect(() => {
        latest.current = { send, addFiles: (files) => void addFiles(files), onTyping, onCancel, onEditLast };
    });

    const tools: { label: string; icon: typeof Bold; on: boolean; run: () => void }[] = [
        {
            label: t('chat.format.bold'),
            icon: Bold,
            on: active.bold,
            run: () => editor.chain().focus().toggleBold().run(),
        },
        {
            label: t('chat.format.italic'),
            icon: Italic,
            on: active.italic,
            run: () => editor.chain().focus().toggleItalic().run(),
        },
        {
            label: t('chat.format.strike'),
            icon: Strikethrough,
            on: active.strike,
            run: () => editor.chain().focus().toggleStrike().run(),
        },
        {
            label: t('chat.format.bulletList'),
            icon: List,
            on: active.bulletList,
            run: () => editor.chain().focus().toggleBulletList().run(),
        },
        {
            label: t('chat.format.orderedList'),
            icon: ListOrdered,
            on: active.orderedList,
            run: () => editor.chain().focus().toggleOrderedList().run(),
        },
        {
            label: t('chat.format.quote'),
            icon: Quote,
            on: active.blockquote,
            run: () => editor.chain().focus().toggleBlockquote().run(),
        },
        {
            label: t('chat.format.code'),
            icon: Code,
            on: active.code,
            run: () => editor.chain().focus().toggleCode().run(),
        },
        {
            label: t('chat.format.codeBlock'),
            icon: SquareCode,
            on: active.codeBlock,
            run: () => editor.chain().focus().toggleCodeBlock().run(),
        },
    ];

    return (
        <div
            data-testid="chat-composer"
            onDragOver={(event) => {
                if (!allowFiles || !event.dataTransfer.types.includes('Files')) return;
                event.preventDefault();
                setDragging(true);
            }}
            onDragLeave={() => setDragging(false)}
            onDrop={(event) => {
                setDragging(false);
                if (!allowFiles || event.dataTransfer.files.length === 0) return;
                event.preventDefault();
                void addFiles([...event.dataTransfer.files]);
            }}
            className={cn(
                '@container rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] focus-within:border-[var(--border-strong)]',
                dragging && 'border-[var(--accent-primary)] bg-[var(--accent-subtle)]',
            )}
        >
            <EditorContent editor={editor} />
            {uploads.length > 0 && (
                <ul className="flex flex-wrap gap-2 px-3 pb-2">
                    {uploads.map((upload) => (
                        <li
                            key={upload.key}
                            className="flex max-w-60 items-center gap-2 rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] px-2 py-1 text-xs"
                        >
                            {upload.file ? (
                                <Paperclip className="size-3.5 shrink-0" />
                            ) : (
                                <Loader2 className="size-3.5 shrink-0 animate-spin" aria-label={t('chat.uploading')} />
                            )}
                            <span className="truncate">{upload.name}</span>
                            <span className="shrink-0 text-[var(--text-muted)]">{formatBytes(upload.size)}</span>
                            <button
                                type="button"
                                className="cursor-pointer rounded p-0.5 hover:bg-[var(--bg-hover)]"
                                aria-label={t('chat.removeFile', { name: upload.name })}
                                onClick={() => setUploads((now) => now.filter((one) => one.key !== upload.key))}
                            >
                                <X className="size-3.5" />
                            </button>
                        </li>
                    ))}
                </ul>
            )}
            <div className="flex items-center gap-0.5 px-1.5 pb-1.5">
                {allowFiles && (
                    <>
                        <Tool label={t('chat.attach')} onClick={() => input.current?.click()}>
                            <Paperclip className="size-4" />
                        </Tool>
                        <input
                            ref={input}
                            type="file"
                            multiple
                            hidden
                            data-testid="chat-file-input"
                            onChange={(event) => {
                                void addFiles([...(event.target.files ?? [])]);
                                event.target.value = '';
                            }}
                        />
                    </>
                )}
                <EmojiPicker onPick={(emoji) => editor.chain().focus().insertContent(emoji).run()}>
                    <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        aria-label={t('chat.emoji')}
                        title={t('chat.emoji')}
                    >
                        <Smile className="size-4" />
                    </Button>
                </EmojiPicker>
                <Tool
                    label={t('chat.mention')}
                    onClick={() => {
                        const before = editor.state.selection.$from.nodeBefore?.text ?? '';
                        editor
                            .chain()
                            .focus()
                            .insertContent(before && !/\s$/.test(before) ? ' @' : '@')
                            .run();
                    }}
                >
                    <AtSign className="size-4" />
                </Tool>
                <div className="mx-1 hidden h-4 w-px bg-[var(--border-default)] @md:block" />
                <div className="hidden items-center gap-0.5 @md:flex">
                    {tools.map(({ label: name, icon: Icon, on, run }) => (
                        <Tool key={name} label={name} pressed={on} onClick={run}>
                            <Icon className="size-4" />
                        </Tool>
                    ))}
                </div>
                <div className="ml-auto flex items-center gap-1.5">
                    {onCancel && (
                        <Button type="button" variant="ghost" size="sm" onClick={onCancel}>
                            {t('common.cancel')}
                        </Button>
                    )}
                    <Button
                        type="button"
                        size={onCancel ? 'sm' : 'icon'}
                        disabled={!canSend}
                        aria-label={onCancel ? undefined : t('chat.send')}
                        title={onCancel ? undefined : t('chat.send')}
                        data-testid="chat-send"
                        onClick={send}
                    >
                        {onCancel ? t('common.save') : <SendHorizontal className="size-4" />}
                    </Button>
                </div>
            </div>
        </div>
    );
}

function Tool({
    label,
    pressed,
    onClick,
    children,
}: {
    label: string;
    pressed?: boolean;
    onClick: () => void;
    children: ReactNode;
}) {
    return (
        <Button
            type="button"
            variant="ghost"
            size="icon"
            aria-label={label}
            title={label}
            aria-pressed={pressed}
            className="aria-pressed:bg-[var(--accent-subtle)] aria-pressed:text-[var(--accent-fg)]"
            onMouseDown={(event) => event.preventDefault()}
            onClick={onClick}
        >
            {children}
        </Button>
    );
}
