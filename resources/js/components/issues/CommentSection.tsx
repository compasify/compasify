import { router } from '@inertiajs/react';
import { Pencil, SmilePlus, Trash2 } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { TipTapEditor, TipTapRenderer } from '@/components/editor/TipTapEditor';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Button } from '@/components/ui/button';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { useTranslation } from '@/i18n';
import type { CommentDto } from '@/types/issue';

const EMOJI_CHOICES = ['👍', '❤️', '🚀', '🎉', '👀', '✅'];

export function CommentSection({
    issueId,
    comments,
    canComment,
    showComposer = true,
    hideEmpty = false,
    openComposerNonce = 0,
    onUpdated,
}: {
    issueId: number;
    comments: CommentDto[];
    canComment: boolean;
    showComposer?: boolean;
    hideEmpty?: boolean;
    openComposerNonce?: number;
    onUpdated?: () => void;
}) {
    const { t } = useTranslation();
    const [composing, setComposing] = useState(false);
    const [draftJson, setDraftJson] = useState<Record<string, unknown> | null>(null);
    const [submitting, setSubmitting] = useState(false);
    const composerRef = useRef<HTMLDivElement | null>(null);

    const [editingId, setEditingId] = useState<number | null>(null);
    const [editJson, setEditJson] = useState<Record<string, unknown> | null>(null);
    const [highlightedHash, setHighlightedHash] = useState('');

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

    const submitComment = (e: React.FormEvent) => {
        e.preventDefault();
        if (!draftJson) return;
        setSubmitting(true);
        router.post(`/issues/${issueId}/comments`, { body_json: draftJson } as never, {
            preserveState: true,
            preserveScroll: true,
            onSuccess: () => {
                setDraftJson(null);
                setComposing(false);
                onUpdated?.();
            },
            onFinish: () => setSubmitting(false),
        });
    };

    const submitEdit = (commentId: number) => {
        if (!editJson) return;
        router.patch(`/issues/${issueId}/comments/${commentId}`, { body_json: editJson } as never, {
            preserveState: true,
            preserveScroll: true,
            onSuccess: () => {
                setEditingId(null);
                setEditJson(null);
                onUpdated?.();
            },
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
                        <form onSubmit={submitComment} className="space-y-2.5">
                            <TipTapEditor
                                value={draftJson}
                                onChange={setDraftJson}
                                placeholder={t('issues.commentPlaceholder')}
                                minHeight="96px"
                                testId="comment-editor"
                            />
                            <div className="flex justify-end gap-2">
                                <Button
                                    type="button"
                                    variant="ghost"
                                    size="sm"
                                    onClick={() => {
                                        setComposing(false);
                                        setDraftJson(null);
                                    }}
                                >
                                    {t('common.cancel')}
                                </Button>
                                <Button
                                    type="submit"
                                    size="sm"
                                    disabled={submitting || !draftJson}
                                    data-testid="submit-comment-btn"
                                >
                                    {submitting ? t('common.saving') : t('issues.postComment')}
                                </Button>
                            </div>
                        </form>
                    )}
                </div>
            )}

            {comments.length === 0 ? (
                !hideEmpty && <p className="py-4 text-xs text-[var(--text-muted)]">{t('issues.noComments')}</p>
            ) : (
                <div className="space-y-4">
                    {comments.map((comment) => {
                        const anchor = `comment-${comment.id}`;
                        const isHighlighted = highlightedHash === `#${anchor}`;
                        const isEditing = editingId === comment.id;

                        return (
                            <div
                                key={comment.id}
                                id={anchor}
                                data-testid={anchor}
                                className={`flex gap-3 rounded-lg p-3 transition-colors ${
                                    isHighlighted
                                        ? 'ring-2 ring-[var(--accent-primary)] bg-[var(--accent-subtle)]/25'
                                        : 'bg-[var(--bg-surface)]'
                                }`}
                            >
                                <Avatar className="h-7 w-7 shrink-0">
                                    {comment.author.avatar_url && (
                                        <AvatarImage src={comment.author.avatar_url} alt={comment.author.name} />
                                    )}
                                    <AvatarFallback className="text-[11px] font-semibold">
                                        {comment.author.name.slice(0, 2).toUpperCase()}
                                    </AvatarFallback>
                                </Avatar>

                                <div className="min-w-0 flex-1 space-y-2">
                                    <div className="flex flex-wrap items-center justify-between gap-2">
                                        <div className="flex items-center gap-2 text-xs">
                                            <span className="font-semibold text-[var(--text-primary)]">
                                                {comment.author.name}
                                            </span>
                                            <a
                                                href={`#${anchor}`}
                                                onClick={() => setHighlightedHash(`#${anchor}`)}
                                                className="text-[var(--text-muted)] hover:underline"
                                            >
                                                {new Date(comment.created_at).toLocaleString()}
                                            </a>
                                            {comment.edited_at && (
                                                <span className="text-[10px] italic text-[var(--text-muted)]">
                                                    ({t('issues.edited')})
                                                </span>
                                            )}
                                        </div>

                                        <div className="flex items-center gap-1">
                                            {canComment && (
                                                <Popover>
                                                    <PopoverTrigger asChild>
                                                        <Button
                                                            type="button"
                                                            variant="ghost"
                                                            size="icon"
                                                            className="h-6 w-6"
                                                            data-testid={`react-btn-${comment.id}`}
                                                        >
                                                            <SmilePlus className="h-3.5 w-3.5 text-[var(--text-muted)]" />
                                                        </Button>
                                                    </PopoverTrigger>
                                                    <PopoverContent className="w-auto p-1.5 flex gap-1" align="end">
                                                        {EMOJI_CHOICES.map((emoji) => (
                                                            <button
                                                                key={emoji}
                                                                type="button"
                                                                onClick={() => toggleReaction(comment.id, emoji)}
                                                                className="rounded px-1.5 py-1 text-sm hover:bg-[var(--bg-hover)] cursor-pointer"
                                                            >
                                                                {emoji}
                                                            </button>
                                                        ))}
                                                    </PopoverContent>
                                                </Popover>
                                            )}
                                            {comment.can_edit && !isEditing && (
                                                <Button
                                                    type="button"
                                                    variant="ghost"
                                                    size="icon"
                                                    className="h-6 w-6"
                                                    onClick={() => {
                                                        setEditingId(comment.id);
                                                        setEditJson(comment.body_json);
                                                    }}
                                                    data-testid={`edit-comment-${comment.id}`}
                                                >
                                                    <Pencil className="h-3 w-3 text-[var(--text-muted)]" />
                                                </Button>
                                            )}
                                            {comment.can_delete && (
                                                <Button
                                                    type="button"
                                                    variant="ghost"
                                                    size="icon"
                                                    className="h-6 w-6"
                                                    onClick={() => deleteComment(comment.id)}
                                                    data-testid={`delete-comment-${comment.id}`}
                                                >
                                                    <Trash2 className="h-3 w-3 text-[var(--danger-fg)]" />
                                                </Button>
                                            )}
                                        </div>
                                    </div>

                                    {isEditing ? (
                                        <div className="space-y-2">
                                            <TipTapEditor value={editJson} onChange={setEditJson} minHeight="80px" />
                                            <div className="flex justify-end gap-2">
                                                <Button
                                                    type="button"
                                                    variant="ghost"
                                                    size="sm"
                                                    onClick={() => setEditingId(null)}
                                                >
                                                    {t('common.cancel')}
                                                </Button>
                                                <Button type="button" size="sm" onClick={() => submitEdit(comment.id)}>
                                                    {t('common.save')}
                                                </Button>
                                            </div>
                                        </div>
                                    ) : (
                                        <TipTapRenderer doc={comment.body_json} fallbackText={comment.body_text} />
                                    )}

                                    {comment.reactions.length > 0 && (
                                        <div className="flex flex-wrap gap-1.5 pt-1">
                                            {comment.reactions.map((r) => (
                                                <button
                                                    key={r.emoji}
                                                    type="button"
                                                    title={r.user_names.join(', ')}
                                                    onClick={() => toggleReaction(comment.id, r.emoji)}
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
                    })}
                </div>
            )}
        </div>
    );
}
