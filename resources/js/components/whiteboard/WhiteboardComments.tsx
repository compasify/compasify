import { Check, MapPin, MessageSquarePlus, Pencil, RotateCcw, Trash2, X } from 'lucide-react';
import { useState } from 'react';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Button } from '@/components/ui/button';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { cn, getInitials } from '@/lib/utils';
import type { Point, View, WhiteboardElement } from '@/lib/whiteboard/elements';
import type { WhiteboardComment, WhiteboardRoom } from '@/types/whiteboard';
import { FloatingButton } from './WhiteboardPalette';

/** Sends something to the board's room and shows what went wrong, if anything. */
export type AskRoom = (method: 'POST' | 'PATCH' | 'PUT' | 'DELETE', path: string, body?: unknown) => Promise<boolean>;

/** A thread being read, or the place of one about to be written. */
export type OpenThread = { id: number } | { x: number; y: number; element_id: string | null };

/** Where a thread sits on the board; nowhere once its element is gone. */
export function threadAt(
    thread: { x: number; y: number; element_id: string | null },
    byId: Map<string, WhiteboardElement>,
): Point | null {
    if (!thread.element_id) return { x: thread.x, y: thread.y };
    const el = byId.get(thread.element_id);
    return el ? { x: el.x + thread.x, y: el.y + thread.y } : null;
}

const threadsOf = (room: WhiteboardRoom) => room.comments.filter((comment) => comment.parent_id === null);

export function CommentPins({
    room,
    byId,
    view,
    open,
    onOpen,
}: {
    room: WhiteboardRoom;
    byId: Map<string, WhiteboardElement>;
    view: View;
    open: OpenThread | null;
    onOpen: (thread: OpenThread) => void;
}) {
    const pins = threadsOf(room).filter(
        (thread) => !thread.resolved || (open && 'id' in open && open.id === thread.id),
    );
    const place = (at: Point) => ({ left: at.x * view.zoom + view.x, top: at.y * view.zoom + view.y });
    const draft = open && !('id' in open) ? threadAt(open, byId) : null;
    const shape =
        'absolute flex h-7 min-w-7 -translate-y-full items-center justify-center gap-1 rounded-full rounded-bl-none border-2 border-[var(--bg-elevated)] shadow-md';
    return (
        <>
            {pins.map((thread) => {
                const at = threadAt(thread, byId);
                if (!at) return null;
                const replies = room.comments.filter((comment) => comment.parent_id === thread.id).length;
                const active = open && 'id' in open && open.id === thread.id;
                return (
                    <button
                        key={thread.id}
                        type="button"
                        aria-label={`${thread.author.name}: ${thread.body.slice(0, 80)}`}
                        className={cn(
                            shape,
                            'cursor-pointer bg-[var(--accent-primary)] px-1.5 text-[11px] font-semibold text-white',
                            active && 'outline-2 outline-offset-1 outline-[var(--accent-primary)]',
                        )}
                        style={place(at)}
                        onPointerDown={(event) => event.stopPropagation()}
                        onDoubleClick={(event) => event.stopPropagation()}
                        onClick={() => onOpen({ id: thread.id })}
                        data-testid="whiteboard-comment-pin"
                    >
                        {getInitials(thread.author.name)}
                        {replies > 0 && <span className="tabular-nums">+{replies}</span>}
                    </button>
                );
            })}
            {draft && <span className={cn(shape, 'bg-[var(--accent-primary)]')} style={place(draft)} />}
        </>
    );
}

function Composer({
    label,
    initial = '',
    autoFocus = false,
    onSend,
    onCancel,
}: {
    label: string;
    initial?: string;
    autoFocus?: boolean;
    onSend: (body: string) => Promise<boolean>;
    onCancel?: () => void;
}) {
    const { t } = useTranslation();
    const [body, setBody] = useState(initial);
    const [busy, setBusy] = useState(false);
    const send = async () => {
        if (!body.trim() || busy) return;
        setBusy(true);
        const ok = await onSend(body.trim());
        setBusy(false);
        if (ok) setBody('');
    };
    return (
        <div className="space-y-2">
            <Textarea
                autoFocus={autoFocus}
                rows={2}
                maxLength={4000}
                value={body}
                placeholder={label}
                aria-label={label}
                onChange={(event) => setBody(event.target.value)}
                onKeyDown={(event) => {
                    if (event.key === 'Enter' && (event.ctrlKey || event.metaKey)) {
                        event.preventDefault();
                        void send();
                    } else if (event.key === 'Escape' && onCancel) {
                        event.stopPropagation();
                        onCancel();
                    }
                }}
            />
            {(body.trim() || onCancel) && (
                <div className="flex justify-end gap-2">
                    {onCancel && (
                        <Button type="button" size="sm" variant="ghost" onClick={onCancel}>
                            {t('common.cancel')}
                        </Button>
                    )}
                    <Button type="button" size="sm" disabled={!body.trim() || busy} onClick={() => void send()}>
                        {t('whiteboardHub.comments.send')}
                    </Button>
                </div>
            )}
        </div>
    );
}

function CommentBody({ comment, ask }: { comment: WhiteboardComment; ask: AskRoom }) {
    const { t, locale } = useTranslation();
    const [editing, setEditing] = useState(false);
    const [deleting, setDeleting] = useState(false);
    return (
        <li className="flex gap-2">
            <Avatar className="h-6 w-6 shrink-0">
                {comment.author.avatar_url && <AvatarImage src={comment.author.avatar_url} alt="" />}
                <AvatarFallback className="bg-[var(--accent-primary)] text-[9px] text-white">
                    {getInitials(comment.author.name)}
                </AvatarFallback>
            </Avatar>
            <div className="min-w-0 flex-1 text-sm">
                <div className="flex items-baseline gap-2">
                    <span className="truncate font-medium">{comment.author.name}</span>
                    <span className="shrink-0 text-[11px] text-[var(--text-muted)]">
                        {new Date(comment.created_at).toLocaleString(locale, {
                            day: 'numeric',
                            month: 'numeric',
                            hour: '2-digit',
                            minute: '2-digit',
                        })}
                        {comment.edited && ` · ${t('whiteboardHub.comments.edited')}`}
                    </span>
                </div>
                {editing ? (
                    <Composer
                        autoFocus
                        label={t('common.edit')}
                        initial={comment.body}
                        onCancel={() => setEditing(false)}
                        onSend={async (body) => {
                            const ok = await ask('PATCH', `/comments/${comment.id}`, { body });
                            if (ok) setEditing(false);
                            return ok;
                        }}
                    />
                ) : (
                    <p className="break-words whitespace-pre-wrap">{comment.body}</p>
                )}
                {!editing && (comment.can_edit || comment.can_delete) && (
                    <div className="mt-0.5 flex gap-3 text-[11px] text-[var(--text-muted)]">
                        {deleting ? (
                            <>
                                <span>{t('whiteboardHub.comments.deleteConfirm')}</span>
                                <button
                                    type="button"
                                    className="cursor-pointer font-medium text-[var(--danger-fg)] hover:underline"
                                    onClick={() => void ask('DELETE', `/comments/${comment.id}`)}
                                >
                                    {t('common.delete')}
                                </button>
                                <button
                                    type="button"
                                    className="cursor-pointer hover:underline"
                                    onClick={() => setDeleting(false)}
                                >
                                    {t('common.cancel')}
                                </button>
                            </>
                        ) : (
                            <>
                                {comment.can_edit && (
                                    <button
                                        type="button"
                                        className="flex cursor-pointer items-center gap-1 hover:text-[var(--text-primary)]"
                                        onClick={() => setEditing(true)}
                                    >
                                        <Pencil className="h-3 w-3" />
                                        {t('common.edit')}
                                    </button>
                                )}
                                {comment.can_delete && (
                                    <button
                                        type="button"
                                        className="flex cursor-pointer items-center gap-1 hover:text-[var(--danger-fg)]"
                                        onClick={() => setDeleting(true)}
                                    >
                                        <Trash2 className="h-3 w-3" />
                                        {t('common.delete')}
                                    </button>
                                )}
                            </>
                        )}
                    </div>
                )}
            </div>
        </li>
    );
}

/** One thread beside its pin: what was said, and room for an answer. */
export function CommentThread({
    room,
    open,
    ask,
    style,
    onClose,
}: {
    room: WhiteboardRoom;
    open: OpenThread;
    ask: AskRoom;
    style: React.CSSProperties;
    onClose: () => void;
}) {
    const { t } = useTranslation();
    const thread = 'id' in open ? room.comments.find((comment) => comment.id === open.id) : null;
    if ('id' in open && !thread) return null;
    const replies = thread ? room.comments.filter((comment) => comment.parent_id === thread.id) : [];
    return (
        <div
            role="dialog"
            aria-label={t('whiteboardHub.comments.title')}
            className="absolute z-30 flex max-h-96 w-80 max-w-[calc(100%-1.5rem)] flex-col rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] shadow-lg"
            style={style}
            onKeyDown={(event) => event.key === 'Escape' && onClose()}
            data-testid="whiteboard-comment-thread"
        >
            <div className="flex items-center gap-0.5 border-b border-[var(--border-subtle)] py-1 pr-1 pl-3">
                <span className="mr-auto text-xs font-semibold text-[var(--text-muted)]">
                    {t(thread ? 'whiteboardHub.comments.title' : 'whiteboardHub.comments.add')}
                </span>
                {thread && room.can_comment && (
                    <FloatingButton
                        icon={thread.resolved ? RotateCcw : Check}
                        label={t(thread.resolved ? 'whiteboardHub.comments.reopen' : 'whiteboardHub.comments.resolve')}
                        onClick={() => {
                            void ask('PATCH', `/comments/${thread.id}`, { resolved: !thread.resolved });
                            if (!thread.resolved) onClose();
                        }}
                        data-testid="whiteboard-comment-resolve"
                    />
                )}
                <FloatingButton icon={X} label={t('common.close')} onClick={onClose} />
            </div>
            <div className="min-h-0 space-y-3 overflow-y-auto p-3">
                {thread && (
                    <ul className="space-y-3">
                        {[thread, ...replies].map((comment) => (
                            <CommentBody key={comment.id} comment={comment} ask={ask} />
                        ))}
                    </ul>
                )}
                {room.can_comment && (
                    <Composer
                        key={thread?.id ?? 'new'}
                        autoFocus={!thread}
                        label={t(thread ? 'whiteboardHub.comments.reply' : 'whiteboardHub.comments.write')}
                        onSend={async (body) => {
                            const place = 'id' in open ? { parent_id: open.id } : open;
                            const ok = await ask('POST', '/comments', { body, ...place });
                            if (ok && !thread) onClose();
                            return ok;
                        }}
                    />
                )}
            </div>
        </div>
    );
}

export function CommentsPanel({
    room,
    byId,
    onOpen,
    onAdd,
}: {
    room: WhiteboardRoom;
    byId: Map<string, WhiteboardElement>;
    onOpen: (thread: WhiteboardComment) => void;
    onAdd: () => void;
}) {
    const { t } = useTranslation();
    const [resolved, setResolved] = useState(false);
    const threads = threadsOf(room);
    const shown = threads.filter((thread) => thread.resolved === resolved).reverse();
    return (
        <>
            <div className="flex items-center gap-2">
                <div className="flex gap-0.5 rounded-md bg-[var(--bg-subtle)] p-0.5">
                    {[false, true].map((item) => (
                        <button
                            key={String(item)}
                            type="button"
                            aria-pressed={resolved === item}
                            onClick={() => setResolved(item)}
                            className={cn(
                                'cursor-pointer rounded px-2 py-1 text-xs font-medium',
                                resolved === item ? 'bg-[var(--bg-elevated)] shadow-2xs' : 'text-[var(--text-muted)]',
                            )}
                        >
                            {t(item ? 'whiteboardHub.comments.resolved' : 'whiteboardHub.comments.open')}{' '}
                            {threads.filter((thread) => thread.resolved === item).length}
                        </button>
                    ))}
                </div>
                {room.can_comment && (
                    <Button
                        type="button"
                        size="sm"
                        variant="outline"
                        className="ml-auto"
                        onClick={onAdd}
                        data-testid="whiteboard-comment-add"
                    >
                        <MessageSquarePlus className="h-3.5 w-3.5" />
                        {t('whiteboardHub.comments.new')}
                    </Button>
                )}
            </div>
            {shown.length === 0 && (
                <p className="py-6 text-center text-sm text-[var(--text-muted)]">
                    {t(resolved ? 'whiteboardHub.comments.noneResolved' : 'whiteboardHub.comments.none')}
                </p>
            )}
            <ul className="space-y-1">
                {shown.map((thread) => {
                    const replies = room.comments.filter((comment) => comment.parent_id === thread.id).length;
                    return (
                        <li key={thread.id}>
                            <button
                                type="button"
                                onClick={() => onOpen(thread)}
                                className="w-full cursor-pointer rounded-md p-2 text-left text-sm hover:bg-[var(--bg-hover)]"
                            >
                                <span className="font-medium">{thread.author.name}</span>
                                <span className="line-clamp-2 break-words">{thread.body}</span>
                                <span className="mt-0.5 flex items-center gap-2 text-xs text-[var(--text-muted)]">
                                    {replies > 0 && t('whiteboardHub.comments.replies', { count: replies })}
                                    {!threadAt(thread, byId) && (
                                        <span className="flex items-center gap-1">
                                            <MapPin className="h-3 w-3" />
                                            {t('whiteboardHub.comments.gone')}
                                        </span>
                                    )}
                                </span>
                            </button>
                        </li>
                    );
                })}
            </ul>
        </>
    );
}
