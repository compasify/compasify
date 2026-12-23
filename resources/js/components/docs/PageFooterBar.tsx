import { MessageSquare, Plus, Search, Tag, X } from 'lucide-react';
import { useMemo, useState } from 'react';
import { toast } from 'sonner';
import { TipTapEditor } from '@/components/editor/TipTapEditor';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { useTranslation } from '@/i18n';
import { docsRequest } from '@/lib/docsApi';
import type { PageCommentDto, PageLabelDto, TipTapDoc } from '@/types/docs';
import { getInitials } from '@/lib/utils';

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

export function PageFooterBar({
    pageId,
    labels,
    orgLabels,
    canEdit,
    canComment,
    commentCount,
    currentUser,
    onAttachLabel,
    onDetachLabel,
    onCommentCreated,
    onOpenComments,
}: {
    pageId: number;
    labels: PageLabelDto[];
    orgLabels: PageLabelDto[];
    canEdit: boolean;
    canComment: boolean;
    commentCount: number;
    currentUser: { name: string; avatar_url?: string | null } | null;
    onAttachLabel: (input: { page_label_id: number } | { name: string }) => void;
    onDetachLabel: (labelId: number) => void;
    onCommentCreated: (comment: PageCommentDto) => void;
    onOpenComments: () => void;
}) {
    const { t } = useTranslation();
    const [labelOpen, setLabelOpen] = useState(false);
    const [labelQuery, setLabelQuery] = useState('');
    const [composing, setComposing] = useState(false);
    const [commentDoc, setCommentDoc] = useState<TipTapDoc | null>(null);
    const [commentVersion, setCommentVersion] = useState(0);
    const [submitting, setSubmitting] = useState(false);

    const attachedIds = useMemo(() => new Set(labels.map((l) => l.id)), [labels]);
    const availableLabels = useMemo(() => {
        const q = labelQuery.trim().toLowerCase();
        return orgLabels.filter((l) => !attachedIds.has(l.id) && (!q || l.name.toLowerCase().includes(q)));
    }, [attachedIds, labelQuery, orgLabels]);

    const exactMatchExists = useMemo(() => {
        const q = labelQuery.trim().toLowerCase();
        if (!q) return false;
        return orgLabels.some((l) => l.name.toLowerCase() === q);
    }, [labelQuery, orgLabels]);

    const submitCreateLabel = () => {
        const trimmed = labelQuery.trim();
        if (!trimmed) return;
        onAttachLabel({ name: trimmed });
        setLabelQuery('');
        setLabelOpen(false);
    };

    const submitComment = async () => {
        if (!commentDoc || !docHasText(commentDoc) || submitting) return;
        setSubmitting(true);
        const res = await docsRequest<PageCommentDto>('POST', `/docs/${pageId}/comments`, {
            body_json: commentDoc,
        });
        setSubmitting(false);
        if (!res.ok || !res.data) {
            toast.error(res.message ?? t('docs.errors.generic'));
            return;
        }
        onCommentCreated(res.data);
        setCommentDoc(null);
        setCommentVersion((v) => v + 1);
        setComposing(false);
    };

    const hasLabelsSection = canEdit || labels.length > 0;
    const hasCommentSection = canComment || commentCount > 0;
    if (!hasLabelsSection && !hasCommentSection) return null;

    const initials = getInitials(currentUser?.name ?? '?');

    return (
        <footer
            className="mt-12 space-y-4 border-t border-[var(--border-subtle)] pt-5"
            data-testid="page-footer-bar"
            data-print-hidden
        >
            {hasLabelsSection && (
                <div className="flex flex-wrap items-center gap-1.5" data-testid="page-footer-labels">
                    {labels.map((label) => (
                        <span
                            key={label.id}
                            className="inline-flex items-center gap-1 rounded-full border border-[var(--border-default)] bg-[var(--bg-surface)] px-2.5 py-0.5 text-xs font-medium text-[var(--text-primary)]"
                            data-testid={`page-footer-label-${label.id}`}
                        >
                            {label.color ? (
                                <span
                                    className="h-2 w-2 shrink-0 rounded-full"
                                    style={{ backgroundColor: label.color }}
                                />
                            ) : (
                                <Tag className="h-3 w-3 shrink-0 text-[var(--text-muted)]" />
                            )}
                            <span>{label.name}</span>
                            {canEdit && (
                                <button
                                    type="button"
                                    aria-label={t('common.remove')}
                                    onClick={() => onDetachLabel(label.id)}
                                    className="ml-0.5 cursor-pointer rounded-full p-0.5 text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                                >
                                    <X className="h-2.5 w-2.5" />
                                </button>
                            )}
                        </span>
                    ))}
                    {canEdit && (
                        <Popover open={labelOpen} onOpenChange={setLabelOpen}>
                            <PopoverTrigger asChild>
                                <Button
                                    type="button"
                                    variant="ghost"
                                    size="sm"
                                    className="h-7 gap-1.5 px-2 text-xs text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                                    data-testid="page-footer-add-label"
                                >
                                    <Tag className="h-3.5 w-3.5" />
                                    <span>{t('docs.footer.addLabels')}</span>
                                </Button>
                            </PopoverTrigger>
                            <PopoverContent align="start" className="w-60 space-y-2 p-2.5">
                                <div className="relative">
                                    <Search className="pointer-events-none absolute left-2 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-muted)]" />
                                    <Input
                                        value={labelQuery}
                                        autoFocus
                                        onChange={(e) => setLabelQuery(e.target.value)}
                                        placeholder={t('docs.footer.labelPlaceholder')}
                                        className="h-8 pl-7 text-xs"
                                        onKeyDown={(e) => {
                                            if (e.key === 'Enter' && labelQuery.trim()) {
                                                e.preventDefault();
                                                submitCreateLabel();
                                            }
                                        }}
                                        data-testid="page-footer-label-input"
                                    />
                                </div>
                                <div className="max-h-44 space-y-0.5 overflow-y-auto scrollbar-thin">
                                    {availableLabels.map((item) => (
                                        <button
                                            key={item.id}
                                            type="button"
                                            onClick={() => {
                                                onAttachLabel({ page_label_id: item.id });
                                                setLabelQuery('');
                                                setLabelOpen(false);
                                            }}
                                            className="flex w-full cursor-pointer items-center gap-2 rounded-md px-2 py-1.5 text-left text-xs text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
                                        >
                                            {item.color ? (
                                                <span
                                                    className="h-2 w-2 shrink-0 rounded-full"
                                                    style={{ backgroundColor: item.color }}
                                                />
                                            ) : (
                                                <Tag className="h-3 w-3 shrink-0 text-[var(--text-muted)]" />
                                            )}
                                            <span className="truncate">{item.name}</span>
                                        </button>
                                    ))}
                                    {labelQuery.trim() && !exactMatchExists && (
                                        <button
                                            type="button"
                                            onClick={submitCreateLabel}
                                            className="flex w-full cursor-pointer items-center gap-2 rounded-md px-2 py-1.5 text-left text-xs text-[var(--accent-fg)] hover:bg-[var(--bg-hover)]"
                                        >
                                            <Plus className="h-3.5 w-3.5 shrink-0" />
                                            <span className="truncate">
                                                {t('docs.footer.createLabel', { name: labelQuery.trim() })}
                                            </span>
                                        </button>
                                    )}
                                </div>
                            </PopoverContent>
                        </Popover>
                    )}
                </div>
            )}

            {hasCommentSection && (
                <div className="space-y-2" data-testid="page-footer-comment">
                    {canComment && composing ? (
                        <div className="flex items-start gap-2.5">
                            <Avatar className="mt-1 h-7 w-7 shrink-0">
                                {currentUser?.avatar_url && (
                                    <AvatarImage src={currentUser.avatar_url} alt={currentUser.name} />
                                )}
                                <AvatarFallback className="bg-[var(--accent-primary)] text-[10px] font-semibold text-white">
                                    {initials}
                                </AvatarFallback>
                            </Avatar>
                            <div className="min-w-0 flex-1 space-y-2 rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-2.5">
                                <TipTapEditor
                                    key={commentVersion}
                                    value={commentDoc}
                                    onChange={setCommentDoc}
                                    placeholder={t('docs.footer.addCommentPlaceholder')}
                                    minHeight="72px"
                                />
                                <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        size="sm"
                                        onClick={() => {
                                            setComposing(false);
                                            setCommentDoc(null);
                                        }}
                                    >
                                        {t('common.cancel')}
                                    </Button>
                                    <Button
                                        type="button"
                                        size="sm"
                                        disabled={submitting || !docHasText(commentDoc)}
                                        onClick={() => void submitComment()}
                                        data-testid="page-footer-comment-submit"
                                    >
                                        {t('docs.footer.postComment')}
                                    </Button>
                                </div>
                            </div>
                        </div>
                    ) : (
                        <div className="flex items-center gap-2.5">
                            {canComment && (
                                <>
                                    <Avatar className="h-7 w-7 shrink-0">
                                        {currentUser?.avatar_url && (
                                            <AvatarImage src={currentUser.avatar_url} alt={currentUser.name} />
                                        )}
                                        <AvatarFallback className="bg-[var(--accent-primary)] text-[10px] font-semibold text-white">
                                            {initials}
                                        </AvatarFallback>
                                    </Avatar>
                                    <button
                                        type="button"
                                        onClick={() => setComposing(true)}
                                        data-testid="page-footer-comment-trigger"
                                        className="flex h-9 min-w-0 flex-1 cursor-pointer items-center rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] px-3 text-left text-xs text-[var(--text-muted)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--text-secondary)]"
                                    >
                                        {t('docs.footer.addCommentPlaceholder')}
                                    </button>
                                </>
                            )}
                            {commentCount > 0 && (
                                <Button
                                    type="button"
                                    variant="ghost"
                                    size="sm"
                                    onClick={onOpenComments}
                                    data-testid="page-footer-view-comments"
                                    className="h-9 shrink-0 gap-1.5 px-2.5 text-xs text-[var(--text-secondary)]"
                                >
                                    <MessageSquare className="h-3.5 w-3.5" />
                                    <span className="tabular-nums">
                                        {t('docs.footer.viewComments', { count: commentCount })}
                                    </span>
                                </Button>
                            )}
                        </div>
                    )}
                </div>
            )}
        </footer>
    );
}
