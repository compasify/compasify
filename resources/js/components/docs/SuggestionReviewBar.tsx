import { Check, CheckCheck, ChevronDown, Eye, Loader2, MessageSquareDiff, Pencil, X, XCircle } from 'lucide-react';
import { useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { type TranslationKey, useTranslation } from '@/i18n';
import { docsRequest } from '@/lib/docsApi';
import type { EditorCollabMode, SuggestionSummary } from '@/components/editor/extensions/SuggestionMarks';

export interface SuggestionDecisionResult {
    decision: 'accept' | 'reject';
    suggestionIds: string[];
    contentVersion?: number;
    updatedAt?: string;
}

export interface SuggestionReviewBarProps {
    pageId: number;
    mode: EditorCollabMode;
    onModeChange: (mode: EditorCollabMode) => void;
    canEdit: boolean;
    canSuggest: boolean;
    isLocked?: boolean;
    showModeToggle?: boolean;
    suggestions: SuggestionSummary[];
    onSelectSuggestion?: (suggestion: SuggestionSummary) => void;
    onDecideSuggestion?: (decision: 'accept' | 'reject', suggestionIds: string[]) => Promise<void> | void;
    onDecisionApplied?: (result: SuggestionDecisionResult) => void;
    onError?: (message: string) => void;
}

function formatShortTime(value: string | null): string {
    if (!value) return '';
    const date = new Date(value);
    if (Number.isNaN(date.getTime())) return '';
    return date.toLocaleString(undefined, {
        month: 'short',
        day: 'numeric',
        hour: '2-digit',
        minute: '2-digit',
    });
}

export function SuggestionReviewBar({
    pageId,
    mode,
    onModeChange,
    canEdit,
    canSuggest,
    isLocked = false,
    showModeToggle = true,
    suggestions,
    onSelectSuggestion,
    onDecideSuggestion,
    onDecisionApplied,
    onError,
}: SuggestionReviewBarProps) {
    const { t } = useTranslation();
    const tr = (key: string, params?: Record<string, string | number>) => t(key as TranslationKey, params);

    const [open, setOpen] = useState(false);
    const [pendingKey, setPendingKey] = useState<string | null>(null);

    const effectiveCanEdit = canEdit && !isLocked;
    const effectiveCanSuggest = (canSuggest || canEdit) && !isLocked;

    const handleDecide = async (decision: 'accept' | 'reject', suggestionIds: string[], actionKey: string) => {
        if (suggestionIds.length === 0 || pendingKey) return;
        setPendingKey(actionKey);
        try {
            if (onDecideSuggestion) {
                await onDecideSuggestion(decision, suggestionIds);
                onDecisionApplied?.({ decision, suggestionIds });
                return;
            }

            if (suggestionIds.length === 1) {
                const res = await docsRequest<{
                    content_version?: number;
                    updated_at?: string;
                }>('POST', `/docs/${pageId}/suggestions/decide`, {
                    suggestion_id: suggestionIds[0],
                    decision,
                });
                if (!res.ok) {
                    onError?.(res.message || tr('docs.suggestions.decideFailed'));
                    return;
                }
                onDecisionApplied?.({
                    decision,
                    suggestionIds,
                    contentVersion: res.data?.content_version,
                    updatedAt: res.data?.updated_at,
                });
            } else {
                let lastVersion: number | undefined;
                let lastUpdated: string | undefined;
                for (const id of suggestionIds) {
                    const res = await docsRequest<{
                        content_version?: number;
                        updated_at?: string;
                    }>('POST', `/docs/${pageId}/suggestions/decide`, {
                        suggestion_id: id,
                        decision,
                    });
                    if (!res.ok) {
                        onError?.(res.message || tr('docs.suggestions.decideFailed'));
                        return;
                    }
                    lastVersion = res.data?.content_version;
                    lastUpdated = res.data?.updated_at;
                }
                onDecisionApplied?.({
                    decision,
                    suggestionIds,
                    contentVersion: lastVersion,
                    updatedAt: lastUpdated,
                });
            }
        } finally {
            setPendingKey(null);
        }
    };

    const allIds = suggestions.map((s) => s.suggestion_id);

    if (!showModeToggle && suggestions.length === 0) {
        return null;
    }

    return (
        <div className="flex flex-wrap items-center gap-1.5" data-testid="suggestion-review-bar">
            {showModeToggle && (
                <div
                    className="inline-flex items-center rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)] p-0.5"
                    role="group"
                    aria-label={tr('docs.suggestions.modeGroup')}
                    data-testid="doc-editor-mode-toggle"
                >
                    {effectiveCanEdit && (
                        <Tooltip>
                            <TooltipTrigger asChild>
                                <button
                                    type="button"
                                    onClick={() => onModeChange('editing')}
                                    data-testid="doc-mode-editing"
                                    data-active={mode === 'editing' ? 'true' : 'false'}
                                    className={`inline-flex items-center gap-1 rounded px-2 py-1 text-xs font-medium transition-colors ${
                                        mode === 'editing'
                                            ? 'bg-[var(--bg-canvas)] text-[var(--text-primary)] shadow-xs'
                                            : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                                    }`}
                                >
                                    <Pencil className="h-3 w-3" />
                                    <span className="hidden sm:inline">{tr('docs.suggestions.mode.editing')}</span>
                                </button>
                            </TooltipTrigger>
                            <TooltipContent>{tr('docs.suggestions.mode.editingHint')}</TooltipContent>
                        </Tooltip>
                    )}

                    {effectiveCanSuggest && (
                        <Tooltip>
                            <TooltipTrigger asChild>
                                <button
                                    type="button"
                                    onClick={() => onModeChange('suggesting')}
                                    data-testid="doc-mode-suggesting"
                                    data-active={mode === 'suggesting' ? 'true' : 'false'}
                                    className={`inline-flex items-center gap-1 rounded px-2 py-1 text-xs font-medium transition-colors ${
                                        mode === 'suggesting'
                                            ? 'bg-[var(--accent-primary)]/15 text-[var(--accent-primary)] shadow-xs'
                                            : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                                    }`}
                                >
                                    <MessageSquareDiff className="h-3 w-3" />
                                    <span className="hidden sm:inline">{tr('docs.suggestions.mode.suggesting')}</span>
                                </button>
                            </TooltipTrigger>
                            <TooltipContent>{tr('docs.suggestions.mode.suggestingHint')}</TooltipContent>
                        </Tooltip>
                    )}

                    <Tooltip>
                        <TooltipTrigger asChild>
                            <button
                                type="button"
                                onClick={() => onModeChange('viewing')}
                                data-testid="doc-mode-viewing"
                                data-active={mode === 'viewing' ? 'true' : 'false'}
                                className={`inline-flex items-center gap-1 rounded px-2 py-1 text-xs font-medium transition-colors ${
                                    mode === 'viewing'
                                        ? 'bg-[var(--bg-canvas)] text-[var(--text-primary)] shadow-xs'
                                        : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                                }`}
                            >
                                <Eye className="h-3 w-3" />
                                <span className="hidden sm:inline">{tr('docs.suggestions.mode.viewing')}</span>
                            </button>
                        </TooltipTrigger>
                        <TooltipContent>{tr('docs.suggestions.mode.viewingHint')}</TooltipContent>
                    </Tooltip>
                </div>
            )}

            {suggestions.length > 0 && (
                <Popover open={open} onOpenChange={setOpen}>
                    <PopoverTrigger asChild>
                        <Button
                            type="button"
                            size="sm"
                            variant="outline"
                            className="h-7 gap-1.5 border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2 text-xs text-[var(--text-primary)]"
                            data-testid="suggestions-popover-trigger"
                        >
                            <MessageSquareDiff className="h-3.5 w-3.5 text-[var(--accent-primary)]" />
                            <span>{tr('docs.suggestions.pendingCount', { count: suggestions.length })}</span>
                            <Badge variant="outline" className="h-4 min-w-4 px-1 text-[10px] font-semibold">
                                {suggestions.length}
                            </Badge>
                            <ChevronDown className="h-3 w-3 text-[var(--text-muted)]" />
                        </Button>
                    </PopoverTrigger>
                    <PopoverContent
                        align="end"
                        className="w-80 border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-0 text-[var(--text-primary)] shadow-lg sm:w-96"
                        data-testid="suggestions-review-popover"
                    >
                        <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-3 py-2">
                            <span className="text-xs font-semibold">
                                {tr('docs.suggestions.title')} ({suggestions.length})
                            </span>
                            {effectiveCanEdit && (
                                <div className="flex items-center gap-1">
                                    <Button
                                        type="button"
                                        size="sm"
                                        variant="ghost"
                                        className="h-6 gap-1 px-1.5 text-[11px] text-[var(--success-fg)] hover:bg-[var(--bg-subtle)]"
                                        disabled={pendingKey !== null}
                                        onClick={() => void handleDecide('accept', allIds, 'accept-all')}
                                        data-testid="suggestions-accept-all"
                                    >
                                        {pendingKey === 'accept-all' ? (
                                            <Loader2 className="h-3 w-3 animate-spin" />
                                        ) : (
                                            <CheckCheck className="h-3 w-3" />
                                        )}
                                        {tr('docs.suggestions.acceptAll')}
                                    </Button>
                                    <Button
                                        type="button"
                                        size="sm"
                                        variant="ghost"
                                        className="h-6 gap-1 px-1.5 text-[11px] text-[var(--danger-fg)] hover:bg-[var(--bg-subtle)]"
                                        disabled={pendingKey !== null}
                                        onClick={() => void handleDecide('reject', allIds, 'reject-all')}
                                        data-testid="suggestions-reject-all"
                                    >
                                        {pendingKey === 'reject-all' ? (
                                            <Loader2 className="h-3 w-3 animate-spin" />
                                        ) : (
                                            <XCircle className="h-3 w-3" />
                                        )}
                                        {tr('docs.suggestions.rejectAll')}
                                    </Button>
                                </div>
                            )}
                        </div>

                        <div className="max-h-80 divide-y divide-[var(--border-subtle)] overflow-y-auto">
                            {suggestions.map((suggestion) => {
                                const timeLabel = formatShortTime(suggestion.created_at);
                                const acceptKey = `accept:${suggestion.suggestion_id}`;
                                const rejectKey = `reject:${suggestion.suggestion_id}`;
                                return (
                                    <div
                                        key={suggestion.suggestion_id}
                                        className="space-y-1.5 p-3 hover:bg-[var(--bg-subtle)]/50"
                                        data-testid={`suggestion-item-${suggestion.suggestion_id}`}
                                    >
                                        <div className="flex items-center justify-between gap-2">
                                            <button
                                                type="button"
                                                onClick={() => {
                                                    onSelectSuggestion?.(suggestion);
                                                    setOpen(false);
                                                }}
                                                className="truncate text-left text-xs font-medium text-[var(--text-primary)] hover:underline"
                                            >
                                                {suggestion.author_name}
                                            </button>
                                            {timeLabel && (
                                                <span className="shrink-0 text-[10px] text-[var(--text-muted)]">
                                                    {timeLabel}
                                                </span>
                                            )}
                                        </div>

                                        <div className="space-y-1 rounded bg-[var(--bg-subtle)] px-2 py-1.5 font-mono text-[11px]">
                                            {suggestion.deleted_text && (
                                                <div className="line-through text-[var(--danger-fg)]">
                                                    - {suggestion.deleted_text}
                                                </div>
                                            )}
                                            {suggestion.inserted_text && (
                                                <div className="text-[var(--success-fg)]">
                                                    + {suggestion.inserted_text}
                                                </div>
                                            )}
                                        </div>

                                        {effectiveCanEdit && (
                                            <div className="flex items-center justify-end gap-1.5">
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant="outline"
                                                    className="h-6 gap-1 border-[var(--border-subtle)] px-2 text-[11px] text-[var(--danger-fg)]"
                                                    disabled={pendingKey !== null}
                                                    onClick={() =>
                                                        void handleDecide(
                                                            'reject',
                                                            [suggestion.suggestion_id],
                                                            rejectKey,
                                                        )
                                                    }
                                                    data-testid={`suggestion-reject-${suggestion.suggestion_id}`}
                                                >
                                                    {pendingKey === rejectKey ? (
                                                        <Loader2 className="h-3 w-3 animate-spin" />
                                                    ) : (
                                                        <X className="h-3 w-3" />
                                                    )}
                                                    {tr('docs.suggestions.reject')}
                                                </Button>
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant="default"
                                                    className="h-6 gap-1 px-2 text-[11px]"
                                                    disabled={pendingKey !== null}
                                                    onClick={() =>
                                                        void handleDecide(
                                                            'accept',
                                                            [suggestion.suggestion_id],
                                                            acceptKey,
                                                        )
                                                    }
                                                    data-testid={`suggestion-accept-${suggestion.suggestion_id}`}
                                                >
                                                    {pendingKey === acceptKey ? (
                                                        <Loader2 className="h-3 w-3 animate-spin" />
                                                    ) : (
                                                        <Check className="h-3 w-3" />
                                                    )}
                                                    {tr('docs.suggestions.accept')}
                                                </Button>
                                            </div>
                                        )}
                                    </div>
                                );
                            })}
                        </div>
                    </PopoverContent>
                </Popover>
            )}
        </div>
    );
}
