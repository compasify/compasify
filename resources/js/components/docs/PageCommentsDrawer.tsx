import { CheckCircle2, MessageSquare, MoreHorizontal, Pencil, Quote, RotateCcw, SmilePlus, Trash2 } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { toast } from 'sonner';
import { TipTapEditor, TipTapRenderer } from '@/components/editor/TipTapEditor';
import {
    AlertDialog,
    AlertDialogAction,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
} from '@/components/ui/alert-dialog';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Button } from '@/components/ui/button';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from '@/components/ui/sheet';
import { Tabs, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { useTranslation } from '@/i18n';
import { docsRequest } from '@/lib/docsApi';
import type { PageCommentDto, TipTapDoc } from '@/types/docs';
import { getInitials } from '@/lib/utils';

const QUICK_REACTIONS = ['👍', '🎉', '❤️', '👀', '🚀', '😄'];

export type PendingAnchor = { anchorId: string; quote: string; from: number; to: number };

function docHasText(doc: TipTapDoc | null): boolean {
    if (!doc) return false;
    const walk = (node: Record<string, unknown>): boolean => {
        if (node.type === 'mention') return true;
        if (typeof node.text === 'string' && node.text.trim()) return true;
        const content = node.content;
        return Array.isArray(content) && content.some((c) => walk(c as Record<string, unknown>));
    };
    return walk(doc);
}

function Composer({
    placeholder,
    submitLabel,
    initial,
    onSubmit,
    onCancel,
    testId,
    focused = false,
}: {
    placeholder: string;
    submitLabel: string;
    initial?: TipTapDoc | null;
    onSubmit: (doc: TipTapDoc) => Promise<boolean>;
    onCancel?: () => void;
    testId?: string;
    /** Whether people can type at once. */
    focused?: boolean;
}) {
    const { t } = useTranslation();
    const box = useRef<HTMLDivElement>(null);
    useEffect(() => {
        if (!focused) return;
        // After the panel has opened, which moves the focus to its first button.
        const frame = setTimeout(
            () => box.current?.querySelector<HTMLElement>('[contenteditable="true"]')?.focus(),
            80,
        );
        return () => clearTimeout(frame);
    }, [focused]);
    const [doc, setDoc] = useState<TipTapDoc | null>(initial ?? null);
    const [busy, setBusy] = useState(false);
    const [version, setVersion] = useState(0);

    return (
        <div ref={box} className="space-y-2" data-testid={testId}>
            <TipTapEditor key={version} value={doc} onChange={setDoc} placeholder={placeholder} minHeight="64px" />
            <div className="flex justify-end gap-2">
                {onCancel && (
                    <Button type="button" variant="ghost" size="sm" onClick={onCancel}>
                        {t('common.cancel')}
                    </Button>
                )}
                <Button
                    type="button"
                    size="sm"
                    disabled={busy || !docHasText(doc)}
                    data-testid={testId ? `${testId}-submit` : undefined}
                    onClick={async () => {
                        if (!doc) return;
                        setBusy(true);
                        const ok = await onSubmit(doc);
                        setBusy(false);
                        if (ok) {
                            setDoc(null);
                            setVersion((v) => v + 1);
                        }
                    }}
                >
                    {submitLabel}
                </Button>
            </div>
        </div>
    );
}

function CommentItem({
    comment,
    pageId,
    currentUserId,
    canComment,
    onUpdated,
    onDeleteRequest,
}: {
    comment: PageCommentDto;
    pageId: number;
    currentUserId: number | null;
    canComment: boolean;
    onUpdated: (comment: PageCommentDto) => void;
    onDeleteRequest: (comment: PageCommentDto) => void;
}) {
    const { t, locale } = useTranslation();
    const [editing, setEditing] = useState(false);
    const [reactOpen, setReactOpen] = useState(false);
    const isAuthor = comment.author?.id === currentUserId;

    const react = async (emoji: string) => {
        setReactOpen(false);
        const res = await docsRequest<PageCommentDto>('POST', `/docs/comments/${comment.id}/reactions`, { emoji });
        if (res.ok && res.data) onUpdated(res.data);
        else toast.error(res.message ?? t('docs.errors.generic'));
    };

    return (
        <div className="flex gap-2" data-testid={`page-comment-${comment.id}`}>
            <Avatar className="h-7 w-7 shrink-0">
                {comment.author?.avatar_url && (
                    <AvatarImage src={comment.author.avatar_url} alt={comment.author.name} />
                )}
                <AvatarFallback className="bg-[var(--accent-primary)] text-[10px] font-semibold text-white">
                    {getInitials(comment.author?.name ?? '?')}
                </AvatarFallback>
            </Avatar>
            <div className="min-w-0 flex-1">
                <div className="flex items-center gap-1.5">
                    <span className="truncate text-[13px] font-semibold text-[var(--text-primary)]">
                        {comment.author?.name ?? '—'}
                    </span>
                    <span className="shrink-0 text-[11px] text-[var(--text-muted)]">
                        {new Date(comment.created_at).toLocaleString(locale === 'vi' ? 'vi-VN' : 'en-US', {
                            dateStyle: 'short',
                            timeStyle: 'short',
                        })}
                    </span>
                    {comment.edited_at && (
                        <span className="text-[10px] italic text-[var(--text-muted)]">
                            ({t('docs.comments.edited')})
                        </span>
                    )}
                    {isAuthor && !editing && (
                        <DropdownMenu>
                            <DropdownMenuTrigger asChild>
                                <button
                                    type="button"
                                    aria-label={t('common.actions')}
                                    className="ml-auto flex h-6 w-6 cursor-pointer items-center justify-center rounded text-[var(--text-muted)] hover:bg-[var(--bg-hover)]"
                                >
                                    <MoreHorizontal className="h-3.5 w-3.5" />
                                </button>
                            </DropdownMenuTrigger>
                            <DropdownMenuContent align="end">
                                <DropdownMenuItem onSelect={() => setEditing(true)}>
                                    <Pencil className="h-3.5 w-3.5" />
                                    {t('common.edit')}
                                </DropdownMenuItem>
                                <DropdownMenuItem
                                    className="text-[var(--danger-fg)]"
                                    onSelect={() => onDeleteRequest(comment)}
                                >
                                    <Trash2 className="h-3.5 w-3.5" />
                                    {t('common.delete')}
                                </DropdownMenuItem>
                            </DropdownMenuContent>
                        </DropdownMenu>
                    )}
                </div>
                {editing ? (
                    <div className="mt-1">
                        <Composer
                            placeholder={t('docs.comments.placeholder')}
                            submitLabel={t('common.save')}
                            initial={comment.body_json}
                            onCancel={() => setEditing(false)}
                            onSubmit={async (doc) => {
                                const res = await docsRequest<PageCommentDto>(
                                    'PATCH',
                                    `/docs/${pageId}/comments/${comment.id}`,
                                    { body_json: doc },
                                );
                                if (res.ok && res.data) {
                                    onUpdated(res.data);
                                    setEditing(false);
                                    return true;
                                }
                                toast.error(res.message ?? t('docs.errors.generic'));
                                return false;
                            }}
                        />
                    </div>
                ) : (
                    <div className="mt-0.5 text-[13px] text-[var(--text-primary)]">
                        <TipTapRenderer doc={comment.body_json} fallbackText={comment.body_text} />
                    </div>
                )}
                <div className="mt-1 flex flex-wrap items-center gap-1">
                    {comment.reactions.map((r) => (
                        <button
                            key={r.emoji}
                            type="button"
                            disabled={!canComment}
                            onClick={() => void react(r.emoji)}
                            className={`inline-flex cursor-pointer items-center gap-1 rounded-full border px-1.5 py-0.5 text-[11px] ${
                                r.reacted
                                    ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                    : 'border-[var(--border-default)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                            }`}
                        >
                            <span>{r.emoji}</span>
                            <span>{r.count}</span>
                        </button>
                    ))}
                    {canComment && (
                        <Popover open={reactOpen} onOpenChange={setReactOpen}>
                            <PopoverTrigger asChild>
                                <button
                                    type="button"
                                    aria-label={t('docs.comments.addReaction')}
                                    className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-full text-[var(--text-muted)] hover:bg-[var(--bg-hover)]"
                                >
                                    <SmilePlus className="h-3.5 w-3.5" />
                                </button>
                            </PopoverTrigger>
                            <PopoverContent align="start" className="flex w-auto gap-1 p-1.5">
                                {QUICK_REACTIONS.map((emoji) => (
                                    <button
                                        key={emoji}
                                        type="button"
                                        onClick={() => void react(emoji)}
                                        className="flex h-7 w-7 cursor-pointer items-center justify-center rounded text-base hover:bg-[var(--bg-hover)]"
                                    >
                                        {emoji}
                                    </button>
                                ))}
                            </PopoverContent>
                        </Popover>
                    )}
                </div>
            </div>
        </div>
    );
}

export function PageCommentsDrawer({
    open,
    onOpenChange,
    pageId,
    comments,
    onCommentsChange,
    canComment,
    currentUserId,
    pendingAnchor,
    onClearPendingAnchor,
    onAnchorCommentCreated,
    activeAnchorId,
    onLocateAnchor,
    onDesign = false,
}: {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    pageId: number;
    comments: PageCommentDto[];
    onCommentsChange: (comments: PageCommentDto[]) => void;
    canComment: boolean;
    currentUserId: number | null;
    pendingAnchor: PendingAnchor | null;
    onClearPendingAnchor: () => void;
    onAnchorCommentCreated: (anchor: PendingAnchor) => void;
    activeAnchorId: string | null;
    onLocateAnchor: (comment: PageCommentDto) => void;
    /** Whether comments point at a drawing rather than at text. */
    onDesign?: boolean;
}) {
    const { t } = useTranslation();
    const [view, setView] = useState<'open' | 'resolved'>('open');
    const [replyTo, setReplyTo] = useState<number | null>(null);
    const [pendingDelete, setPendingDelete] = useState<PageCommentDto | null>(null);

    const roots = comments.filter((c) => !c.parent_comment_id);
    const repliesOf = (id: number) =>
        comments.filter((c) => c.parent_comment_id === id).sort((a, b) => a.created_at.localeCompare(b.created_at));
    const visibleRoots = roots
        .filter((c) => (view === 'open' ? !c.resolved_at : !!c.resolved_at))
        .sort((a, b) => b.created_at.localeCompare(a.created_at));

    const upsert = (comment: PageCommentDto) => {
        const exists = comments.some((c) => c.id === comment.id);
        onCommentsChange(exists ? comments.map((c) => (c.id === comment.id ? comment : c)) : [...comments, comment]);
    };

    const create = async (body: Record<string, unknown>): Promise<PageCommentDto | null> => {
        const res = await docsRequest<PageCommentDto>('POST', `/docs/${pageId}/comments`, body);
        if (res.ok && res.data) {
            upsert(res.data);
            return res.data;
        }
        toast.error(res.message ?? t('docs.errors.generic'));
        return null;
    };

    const toggleResolve = async (comment: PageCommentDto) => {
        const res = await docsRequest<PageCommentDto>(
            comment.resolved_at ? 'DELETE' : 'POST',
            `/docs/${pageId}/comments/${comment.id}/resolve`,
            {},
        );
        if (res.ok && res.data && typeof res.data === 'object' && 'id' in res.data) upsert(res.data);
        else if (res.ok) {
            const list = await docsRequest<{ comments: PageCommentDto[] }>('GET', `/docs/${pageId}/comments`);
            if (list.ok && list.data) onCommentsChange(list.data.comments);
        } else toast.error(res.message ?? t('docs.errors.generic'));
    };

    const confirmDelete = async () => {
        if (!pendingDelete) return;
        const target = pendingDelete;
        setPendingDelete(null);
        const res = await docsRequest('DELETE', `/docs/${pageId}/comments/${target.id}`);
        if (res.ok) {
            onCommentsChange(comments.filter((c) => c.id !== target.id && c.parent_comment_id !== target.id));
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    return (
        <Sheet open={open} onOpenChange={onOpenChange}>
            <SheetContent
                side="right"
                className="flex w-full flex-col gap-0 p-0 sm:max-w-md"
                data-testid="page-comments-drawer"
            >
                <SheetHeader className="border-b border-[var(--border-subtle)] px-4 py-3">
                    <SheetTitle className="flex items-center gap-2">
                        <MessageSquare className="h-4 w-4" />
                        {t('docs.comments.title')}
                    </SheetTitle>
                    <SheetDescription>
                        {t(onDesign ? 'interface.comments.description' : 'docs.comments.description')}
                    </SheetDescription>
                    <Tabs value={view} onValueChange={(v) => setView(v as 'open' | 'resolved')}>
                        <TabsList>
                            <TabsTrigger value="open" className="text-xs">
                                {t('docs.comments.open', { count: roots.filter((c) => !c.resolved_at).length })}
                            </TabsTrigger>
                            <TabsTrigger value="resolved" className="text-xs">
                                {t('docs.comments.resolved', { count: roots.filter((c) => c.resolved_at).length })}
                            </TabsTrigger>
                        </TabsList>
                    </Tabs>
                </SheetHeader>

                <div className="min-h-0 flex-1 space-y-3 overflow-y-auto px-4 py-3">
                    {pendingAnchor && canComment && (
                        <div
                            className="space-y-2 rounded-lg border border-[var(--accent-primary)] bg-[var(--accent-subtle)]/40 p-3"
                            data-testid="pending-inline-comment"
                        >
                            <p className="flex items-start gap-1.5 text-xs italic text-[var(--text-secondary)]">
                                <Quote className="mt-0.5 h-3 w-3 shrink-0" />
                                <span className="line-clamp-3">{pendingAnchor.quote}</span>
                            </p>
                            <Composer
                                key={pendingAnchor.anchorId}
                                focused
                                placeholder={t(
                                    onDesign ? 'interface.comments.placeholder' : 'docs.comments.inlinePlaceholder',
                                )}
                                submitLabel={t('docs.comments.comment')}
                                onCancel={onClearPendingAnchor}
                                testId="inline-comment-composer"
                                onSubmit={async (doc) => {
                                    const created = await create({
                                        body_json: doc,
                                        anchor_id: pendingAnchor.anchorId,
                                        anchor_quote: pendingAnchor.quote.slice(0, 1000),
                                    });
                                    if (created) {
                                        onAnchorCommentCreated(pendingAnchor);
                                        return true;
                                    }
                                    return false;
                                }}
                            />
                        </div>
                    )}

                    {visibleRoots.length === 0 ? (
                        <p className="py-8 text-center text-xs text-[var(--text-muted)]">
                            {view === 'resolved'
                                ? t('docs.comments.emptyResolved')
                                : t(onDesign ? 'interface.comments.empty' : 'docs.comments.emptyOpen')}
                        </p>
                    ) : (
                        visibleRoots.map((thread) => (
                            <div
                                key={thread.id}
                                id={`comment-thread-${thread.id}`}
                                data-anchor-thread={thread.anchor_id ?? undefined}
                                className={`space-y-3 rounded-lg border p-3 ${
                                    thread.anchor_id && thread.anchor_id === activeAnchorId
                                        ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)]/30'
                                        : 'border-[var(--border-subtle)] bg-[var(--bg-surface)]'
                                }`}
                            >
                                {thread.anchor_quote && (
                                    <button
                                        type="button"
                                        onClick={() => onLocateAnchor(thread)}
                                        className="flex w-full cursor-pointer items-start gap-1.5 rounded border-l-2 border-[#E2B203] bg-[var(--bg-subtle)] px-2 py-1 text-left text-xs italic text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                                    >
                                        <Quote className="mt-0.5 h-3 w-3 shrink-0" />
                                        <span className="line-clamp-2">{thread.anchor_quote}</span>
                                    </button>
                                )}
                                <CommentItem
                                    comment={thread}
                                    pageId={pageId}
                                    currentUserId={currentUserId}
                                    canComment={canComment}
                                    onUpdated={upsert}
                                    onDeleteRequest={setPendingDelete}
                                />
                                {repliesOf(thread.id).map((reply) => (
                                    <div key={reply.id} className="pl-6">
                                        <CommentItem
                                            comment={reply}
                                            pageId={pageId}
                                            currentUserId={currentUserId}
                                            canComment={canComment}
                                            onUpdated={upsert}
                                            onDeleteRequest={setPendingDelete}
                                        />
                                    </div>
                                ))}
                                <div className="flex items-center gap-1 pl-9">
                                    {canComment && replyTo !== thread.id && (
                                        <Button
                                            type="button"
                                            variant="ghost"
                                            size="sm"
                                            className="h-7 px-2 text-xs"
                                            onClick={() => setReplyTo(thread.id)}
                                        >
                                            {t('docs.comments.reply')}
                                        </Button>
                                    )}
                                    {canComment && (
                                        <Button
                                            type="button"
                                            variant="ghost"
                                            size="sm"
                                            className="h-7 gap-1 px-2 text-xs"
                                            data-testid={`comment-resolve-${thread.id}`}
                                            onClick={() => void toggleResolve(thread)}
                                        >
                                            {thread.resolved_at ? (
                                                <>
                                                    <RotateCcw className="h-3 w-3" />
                                                    {t('docs.comments.reopen')}
                                                </>
                                            ) : (
                                                <>
                                                    <CheckCircle2 className="h-3 w-3" />
                                                    {t('docs.comments.resolve')}
                                                </>
                                            )}
                                        </Button>
                                    )}
                                </div>
                                {replyTo === thread.id && (
                                    <div className="pl-9">
                                        <Composer
                                            placeholder={t('docs.comments.replyPlaceholder')}
                                            submitLabel={t('docs.comments.reply')}
                                            onCancel={() => setReplyTo(null)}
                                            onSubmit={async (doc) => {
                                                const created = await create({
                                                    body_json: doc,
                                                    parent_comment_id: thread.id,
                                                });
                                                if (created) setReplyTo(null);
                                                return created !== null;
                                            }}
                                        />
                                    </div>
                                )}
                            </div>
                        ))
                    )}
                </div>

                {canComment && view === 'open' && (
                    <div className="border-t border-[var(--border-subtle)] px-4 py-3">
                        <Composer
                            placeholder={t('docs.comments.placeholder')}
                            submitLabel={t('docs.comments.comment')}
                            testId="page-comment-composer"
                            onSubmit={async (doc) => (await create({ body_json: doc })) !== null}
                        />
                    </div>
                )}

                <AlertDialog open={pendingDelete !== null} onOpenChange={(o) => !o && setPendingDelete(null)}>
                    <AlertDialogContent>
                        <AlertDialogHeader>
                            <AlertDialogTitle>{t('docs.comments.deleteTitle')}</AlertDialogTitle>
                            <AlertDialogDescription>{t('docs.comments.deleteDesc')}</AlertDialogDescription>
                        </AlertDialogHeader>
                        <AlertDialogFooter>
                            <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                            <AlertDialogAction onClick={() => void confirmDelete()}>
                                {t('common.delete')}
                            </AlertDialogAction>
                        </AlertDialogFooter>
                    </AlertDialogContent>
                </AlertDialog>
            </SheetContent>
        </Sheet>
    );
}
