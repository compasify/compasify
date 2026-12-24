import { router } from '@inertiajs/react';
import { CheckCircle2, Lock, MessageSquareReply, Pencil, RotateCcw, SmilePlus, Trash2 } from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';
import { TipTapEditor, TipTapRenderer } from '@/components/editor/TipTapEditor';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';
import type { CommentDto } from '@/types/issue';
import { getInitials } from '@/lib/utils';

const EMOJI_CHOICES = ['👍', '❤️', '🚀', '🎉', '👀', '✅'];

function isSubmitShortcut(event: React.KeyboardEvent): boolean {
    return event.key === 'Enter' && (event.ctrlKey || event.metaKey) && !event.nativeEvent.isComposing;
}

export function CommentSection({
    issueId,
    comments,
    canComment,
    showComposer = true,
    hideEmpty = false,
    openComposerNonce = 0,
    aiEnabled = false,
    aiProjectId,
    aiContextTitle,
    onUpdated,
}: {
    issueId: number;
    comments: CommentDto[];
    canComment: boolean;
    showComposer?: boolean;
    hideEmpty?: boolean;
    openComposerNonce?: number;
    aiEnabled?: boolean;
    aiProjectId?: number;
    aiContextTitle?: string;
    onUpdated?: () => void;
}) {
    const { t, locale } = useTranslation();
    const [composing, setComposing] = useState(false);
    const [draftJson, setDraftJson] = useState<Record<string, unknown> | null>(null);
    const [draftInternal, setDraftInternal] = useState(false);
    const [submitting, setSubmitting] = useState(false);
    const composerRef = useRef<HTMLDivElement | null>(null);

    const [replyingToId, setReplyingToId] = useState<number | null>(null);
    const [replyJson, setReplyJson] = useState<Record<string, unknown> | null>(null);
    const [replyInternal, setReplyInternal] = useState(false);
    const [submittingReply, setSubmittingReply] = useState(false);

    const [editingId, setEditingId] = useState<number | null>(null);
    const [editJson, setEditJson] = useState<Record<string, unknown> | null>(null);
    const [submittingEdit, setSubmittingEdit] = useState(false);
    const [highlightedHash, setHighlightedHash] = useState('');

    const { rootComments, repliesByParent } = useMemo(() => {
        const byId = new Set(comments.map((c) => c.id));
        const roots: CommentDto[] = [];
        const replies = new Map<number, CommentDto[]>();
        for (const c of comments) {
            if (c.parent_comment_id && byId.has(c.parent_comment_id)) {
                const list = replies.get(c.parent_comment_id) ?? [];
                list.push(c);
                replies.set(c.parent_comment_id, list);
            } else {
                roots.push(c);
            }
        }
        return { rootComments: roots, repliesByParent: replies };
    }, [comments]);

    useEffect(() => {
        if (typeof window !== 'undefined') {
            setHighlightedHash(window.location.hash);
        }
    }, []);

    useEffect(() => {
        if (!openComposerNonce || !canComment || !showComposer || typeof window === 'undefined') return;
        setComposing(true);
        const timer = window.setTimeout(() => {
            composerRef.current?.scrollIntoView({ behavior: 'smooth', block: 'center' });
            composerRef.current?.querySelector<HTMLElement>('.ProseMirror')?.focus();
        }, 40);
        return () => window.clearTimeout(timer);
    }, [openComposerNonce, canComment, showComposer]);

    const submitCommentDraft = () => {
        if (!draftJson || submitting) return;
        setSubmitting(true);
        router.post(`/issues/${issueId}/comments`, { body_json: draftJson, is_internal: draftInternal } as never, {
            preserveState: true,
            preserveScroll: true,
            onSuccess: () => {
                setDraftJson(null);
                setDraftInternal(false);
                setComposing(false);
                onUpdated?.();
            },
            onFinish: () => setSubmitting(false),
        });
    };

    const submitReply = (parentId: number) => {
        if (!replyJson || submittingReply) return;
        setSubmittingReply(true);
        router.post(
            `/issues/${issueId}/comments`,
            { body_json: replyJson, parent_comment_id: parentId, is_internal: replyInternal } as never,
            {
                preserveState: true,
                preserveScroll: true,
                onSuccess: () => {
                    setReplyJson(null);
                    setReplyInternal(false);
                    setReplyingToId(null);
                    onUpdated?.();
                },
                onFinish: () => setSubmittingReply(false),
            },
        );
    };

    const toggleResolve = (comment: CommentDto) => {
        const endpoint = comment.resolved_at
            ? `/issues/${issueId}/comments/${comment.id}/reopen`
            : `/issues/${issueId}/comments/${comment.id}/resolve`;
        router.post(endpoint, {}, { preserveState: true, preserveScroll: true, onSuccess: onUpdated });
    };

    const submitEdit = (commentId: number) => {
        if (!editJson || submittingEdit) return;
        setSubmittingEdit(true);
        router.patch(`/issues/${issueId}/comments/${commentId}`, { body_json: editJson } as never, {
            preserveState: true,
            preserveScroll: true,
            onSuccess: () => {
                setEditingId(null);
                setEditJson(null);
                onUpdated?.();
            },
            onFinish: () => setSubmittingEdit(false),
        });
    };

    const deleteComment = (commentId: number) => {
        router.delete(`/issues/${issueId}/comments/${commentId}`, {
            preserveState: true,
            preserveScroll: true,
            onSuccess: onUpdated,
        });
    };

    const toggleReaction = (commentId: number, emoji: string) => {
        router.post(
            `/comments/${commentId}/reactions`,
            { emoji },
            { preserveState: true, preserveScroll: true, onSuccess: onUpdated },
        );
    };

    return (
        <div className="space-y-4">
            {showComposer && canComment && (
                <div ref={composerRef} className="print:hidden">
                    {!composing ? (
                        <button
                            type="button"
                            onClick={() => setComposing(true)}
                            data-testid="open-comment-composer"
                            className="w-full rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] px-3.5 py-2.5 text-left text-sm text-[var(--text-muted)] hover:border-[var(--accent-primary)] cursor-pointer"
                        >
                            {t('issues.addComment')}
                        </button>
                    ) : (
                        <form
                            onSubmit={(e) => {
                                e.preventDefault();
                                submitCommentDraft();
                            }}
                            data-inline-editing="true"
                            onKeyDown={(e) => {
                                if (isSubmitShortcut(e)) {
                                    e.preventDefault();
                                    submitCommentDraft();
                                    return;
                                }
                                if (
                                    e.key === 'Escape' &&
                                    !document.querySelector(
                                        '.tippy-box, [data-tippy-root], [data-radix-popper-content-wrapper]',
                                    )
                                ) {
                                    e.preventDefault();
                                    e.stopPropagation();
                                    setComposing(false);
                                }
                            }}
                            className="space-y-2.5"
                        >
                            <TipTapEditor
                                value={draftJson}
                                onChange={setDraftJson}
                                placeholder={t('issues.commentPlaceholder')}
                                minHeight="96px"
                                testId="comment-editor"
                                aiEnabled={aiEnabled}
                                aiProjectId={aiProjectId}
                                aiContextTitle={aiContextTitle}
                            />
                            <div className="flex flex-wrap items-center justify-between gap-2">
                                <label className="inline-flex items-center gap-2 text-xs text-[var(--text-secondary)] cursor-pointer">
                                    <Switch
                                        checked={draftInternal}
                                        onCheckedChange={setDraftInternal}
                                        data-testid="comment-internal-switch"
                                    />
                                    <Lock className="h-3.5 w-3.5 text-amber-600 dark:text-amber-400" />
                                    <span>{t('commentThreads.internalNoteToggle')}</span>
                                </label>
                                <div className="flex justify-end gap-2">
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        size="sm"
                                        onClick={() => {
                                            setComposing(false);
                                            setDraftJson(null);
                                            setDraftInternal(false);
                                        }}
                                    >
                                        {t('common.cancel')}
                                    </Button>
                                    <Button
                                        type="submit"
                                        size="sm"
                                        disabled={submitting || !draftJson}
                                        data-testid="submit-comment-btn"
                                        title={t('issues.submitCommentShortcut')}
                                    >
                                        {submitting ? t('common.saving') : t('issues.postComment')}
                                    </Button>
                                </div>
                            </div>
                            {draftInternal && (
                                <p className="rounded-md border border-amber-400/40 bg-amber-50 px-2.5 py-1.5 text-xs text-amber-900 dark:bg-amber-950/40 dark:text-amber-200">
                                    {t('commentThreads.internalNoteHint')}
                                </p>
                            )}
                        </form>
                    )}
                </div>
            )}

            {comments.length === 0 ? (
                !hideEmpty && <p className="py-4 text-xs text-[var(--text-muted)]">{t('issues.noComments')}</p>
            ) : (
                <div className="space-y-4">
                    {rootComments.map((comment) => {
                        const replies = repliesByParent.get(comment.id) ?? [];
                        const renderCommentCard = (item: CommentDto, isReply: boolean) => {
                            const anchor = `comment-${item.id}`;
                            const isHighlighted = highlightedHash === `#${anchor}`;
                            const isEditing = editingId === item.id;
                            const isResolved = Boolean(item.resolved_at);

                            return (
                                <div
                                    key={item.id}
                                    id={anchor}
                                    data-testid={anchor}
                                    className={`flex gap-3 rounded-lg p-3 transition-colors ${
                                        isHighlighted
                                            ? 'ring-2 ring-[var(--accent-primary)] bg-[var(--accent-subtle)]/25'
                                            : item.is_internal
                                              ? 'border border-amber-400/40 bg-amber-50/70 dark:bg-amber-950/30'
                                              : 'bg-[var(--bg-surface)]'
                                    } ${isResolved ? 'opacity-75' : ''}`}
                                >
                                    <Avatar className="h-7 w-7 shrink-0">
                                        {item.author.avatar_url && (
                                            <AvatarImage src={item.author.avatar_url} alt={item.author.name} />
                                        )}
                                        <AvatarFallback className="text-[11px] font-semibold">
                                            {getInitials(item.author.name)}
                                        </AvatarFallback>
                                    </Avatar>

                                    <div className="min-w-0 flex-1 space-y-2">
                                        <div className="flex flex-wrap items-center justify-between gap-2">
                                            <div className="flex flex-wrap items-center gap-2 text-xs">
                                                <span className="font-semibold text-[var(--text-primary)]">
                                                    {item.author.name}
                                                </span>
                                                <a
                                                    href={`#${anchor}`}
                                                    onClick={() => setHighlightedHash(`#${anchor}`)}
                                                    className="text-[var(--text-muted)] hover:underline"
                                                >
                                                    {new Date(item.created_at).toLocaleString(locale)}
                                                </a>
                                                {item.edited_at && (
                                                    <span className="text-[10px] italic text-[var(--text-muted)]">
                                                        ({t('issues.edited')})
                                                    </span>
                                                )}
                                                {item.is_internal && (
                                                    <Badge variant="warning" className="gap-1 text-[10px]">
                                                        <Lock className="h-2.5 w-2.5" />
                                                        <span>{t('commentThreads.internalNote')}</span>
                                                    </Badge>
                                                )}
                                                {isResolved && (
                                                    <Badge variant="success" className="gap-1 text-[10px]">
                                                        <CheckCircle2 className="h-2.5 w-2.5" />
                                                        <span>{t('commentThreads.resolvedBadge')}</span>
                                                    </Badge>
                                                )}
                                            </div>

                                            <div className="flex items-center gap-1">
                                                {canComment && !isReply && (
                                                    <>
                                                        <Button
                                                            type="button"
                                                            variant="ghost"
                                                            size="icon"
                                                            className="h-6 w-6"
                                                            title={t('commentThreads.reply')}
                                                            aria-label={t('commentThreads.reply')}
                                                            onClick={() => {
                                                                setReplyingToId(
                                                                    replyingToId === item.id ? null : item.id,
                                                                );
                                                                setReplyInternal(Boolean(item.is_internal));
                                                            }}
                                                            data-testid={`reply-comment-${item.id}`}
                                                        >
                                                            <MessageSquareReply className="h-3.5 w-3.5 text-[var(--text-muted)]" />
                                                        </Button>
                                                        <Button
                                                            type="button"
                                                            variant="ghost"
                                                            size="icon"
                                                            className="h-6 w-6"
                                                            title={
                                                                isResolved
                                                                    ? t('commentThreads.reopen')
                                                                    : t('commentThreads.resolve')
                                                            }
                                                            aria-label={
                                                                isResolved
                                                                    ? t('commentThreads.reopen')
                                                                    : t('commentThreads.resolve')
                                                            }
                                                            onClick={() => toggleResolve(item)}
                                                            data-testid={`resolve-comment-${item.id}`}
                                                        >
                                                            {isResolved ? (
                                                                <RotateCcw className="h-3.5 w-3.5 text-[var(--text-muted)]" />
                                                            ) : (
                                                                <CheckCircle2 className="h-3.5 w-3.5 text-emerald-600 dark:text-emerald-400" />
                                                            )}
                                                        </Button>
                                                    </>
                                                )}
                                                {canComment && (
                                                    <Popover>
                                                        <PopoverTrigger asChild>
                                                            <Button
                                                                type="button"
                                                                variant="ghost"
                                                                size="icon"
                                                                className="h-6 w-6"
                                                                data-testid={`react-btn-${item.id}`}
                                                            >
                                                                <SmilePlus className="h-3.5 w-3.5 text-[var(--text-muted)]" />
                                                            </Button>
                                                        </PopoverTrigger>
                                                        <PopoverContent className="w-auto p-1.5 flex gap-1" align="end">
                                                            {EMOJI_CHOICES.map((emoji) => (
                                                                <button
                                                                    key={emoji}
                                                                    type="button"
                                                                    onClick={() => toggleReaction(item.id, emoji)}
                                                                    className="rounded px-1.5 py-1 text-sm hover:bg-[var(--bg-hover)] cursor-pointer"
                                                                >
                                                                    {emoji}
                                                                </button>
                                                            ))}
                                                        </PopoverContent>
                                                    </Popover>
                                                )}
                                                {item.can_edit && !isEditing && (
                                                    <Button
                                                        type="button"
                                                        variant="ghost"
                                                        size="icon"
                                                        className="h-6 w-6"
                                                        onClick={() => {
                                                            setEditingId(item.id);
                                                            setEditJson(item.body_json);
                                                        }}
                                                        data-testid={`edit-comment-${item.id}`}
                                                    >
                                                        <Pencil className="h-3 w-3 text-[var(--text-muted)]" />
                                                    </Button>
                                                )}
                                                {item.can_delete && (
                                                    <Button
                                                        type="button"
                                                        variant="ghost"
                                                        size="icon"
                                                        className="h-6 w-6"
                                                        onClick={() => deleteComment(item.id)}
                                                        data-testid={`delete-comment-${item.id}`}
                                                    >
                                                        <Trash2 className="h-3 w-3 text-[var(--danger-fg)]" />
                                                    </Button>
                                                )}
                                            </div>
                                        </div>

                                        {isEditing ? (
                                            <div
                                                className="space-y-2"
                                                data-inline-editing="true"
                                                onKeyDown={(e) => {
                                                    if (isSubmitShortcut(e)) {
                                                        e.preventDefault();
                                                        submitEdit(item.id);
                                                        return;
                                                    }
                                                    if (
                                                        e.key === 'Escape' &&
                                                        !document.querySelector(
                                                            '.tippy-box, [data-tippy-root], [data-radix-popper-content-wrapper]',
                                                        )
                                                    ) {
                                                        e.preventDefault();
                                                        e.stopPropagation();
                                                        setEditingId(null);
                                                        setEditJson(null);
                                                    }
                                                }}
                                            >
                                                <TipTapEditor
                                                    value={editJson}
                                                    onChange={setEditJson}
                                                    minHeight="80px"
                                                    aiEnabled={aiEnabled}
                                                    aiProjectId={aiProjectId}
                                                    aiContextTitle={aiContextTitle}
                                                />
                                                <div className="flex justify-end gap-2">
                                                    <Button
                                                        type="button"
                                                        variant="ghost"
                                                        size="sm"
                                                        onClick={() => setEditingId(null)}
                                                    >
                                                        {t('common.cancel')}
                                                    </Button>
                                                    <Button
                                                        type="button"
                                                        size="sm"
                                                        disabled={submittingEdit}
                                                        onClick={() => submitEdit(item.id)}
                                                    >
                                                        {t('common.save')}
                                                    </Button>
                                                </div>
                                            </div>
                                        ) : (
                                            <TipTapRenderer doc={item.body_json} fallbackText={item.body_text} />
                                        )}

                                        {item.reactions.length > 0 && (
                                            <div className="flex flex-wrap gap-1.5 pt-1">
                                                {item.reactions.map((r) => (
                                                    <button
                                                        key={r.emoji}
                                                        type="button"
                                                        title={r.user_names.join(', ')}
                                                        onClick={() => toggleReaction(item.id, r.emoji)}
                                                        className={`inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-xs cursor-pointer ${
                                                            r.reacted_by_me
                                                                ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                                                : 'border-[var(--border-default)] bg-[var(--bg-canvas)] text-[var(--text-secondary)]'
                                                        }`}
                                                    >
                                                        <span>{r.emoji}</span>
                                                        <span className="font-medium">{r.count}</span>
                                                    </button>
                                                ))}
                                            </div>
                                        )}
                                    </div>
                                </div>
                            );
                        };

                        return (
                            <div key={comment.id} className="space-y-2">
                                {renderCommentCard(comment, false)}
                                {(replies.length > 0 || replyingToId === comment.id) && (
                                    <div className="ml-6 space-y-2 border-l-2 border-[var(--border-subtle)] pl-3">
                                        {replies.map((reply) => renderCommentCard(reply, true))}
                                        {replyingToId === comment.id && (
                                            <div
                                                data-inline-editing="true"
                                                onKeyDown={(e) => {
                                                    if (isSubmitShortcut(e)) {
                                                        e.preventDefault();
                                                        submitReply(comment.id);
                                                        return;
                                                    }
                                                    if (
                                                        e.key === 'Escape' &&
                                                        !document.querySelector(
                                                            '.tippy-box, [data-tippy-root], [data-radix-popper-content-wrapper]',
                                                        )
                                                    ) {
                                                        e.preventDefault();
                                                        e.stopPropagation();
                                                        setReplyingToId(null);
                                                        setReplyJson(null);
                                                    }
                                                }}
                                                className="space-y-2 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-2.5"
                                            >
                                                <TipTapEditor
                                                    value={replyJson}
                                                    onChange={setReplyJson}
                                                    placeholder={t('commentThreads.replyPlaceholder')}
                                                    minHeight="72px"
                                                    aiEnabled={aiEnabled}
                                                    aiProjectId={aiProjectId}
                                                    aiContextTitle={aiContextTitle}
                                                />
                                                <div className="flex flex-wrap items-center justify-between gap-2">
                                                    <label className="inline-flex items-center gap-2 text-xs text-[var(--text-secondary)] cursor-pointer">
                                                        <Switch
                                                            checked={replyInternal}
                                                            onCheckedChange={setReplyInternal}
                                                        />
                                                        <Lock className="h-3 w-3 text-amber-600 dark:text-amber-400" />
                                                        <span>{t('commentThreads.internalNote')}</span>
                                                    </label>
                                                    <div className="flex gap-2">
                                                        <Button
                                                            type="button"
                                                            variant="ghost"
                                                            size="sm"
                                                            onClick={() => {
                                                                setReplyingToId(null);
                                                                setReplyJson(null);
                                                            }}
                                                        >
                                                            {t('common.cancel')}
                                                        </Button>
                                                        <Button
                                                            type="button"
                                                            size="sm"
                                                            disabled={submittingReply || !replyJson}
                                                            onClick={() => submitReply(comment.id)}
                                                        >
                                                            {t('commentThreads.reply')}
                                                        </Button>
                                                    </div>
                                                </div>
                                            </div>
                                        )}
                                    </div>
                                )}
                            </div>
                        );
                    })}
                </div>
            )}
        </div>
    );
}
