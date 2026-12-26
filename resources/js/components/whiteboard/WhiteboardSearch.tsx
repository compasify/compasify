import { ChevronDown, ChevronUp, Search, X } from 'lucide-react';
import { useMemo, useState } from 'react';
import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';
import { inReadingOrder } from '@/lib/whiteboard/arrange';
import type { WhiteboardElement } from '@/lib/whiteboard/elements';
import { textOf } from '@/lib/whiteboard/table';
import type { WhiteboardIssue } from '@/types/whiteboard';
import { FLOATING_BAR, FloatingButton } from './WhiteboardPalette';

const plain = (text: string) => text.toLowerCase().normalize('NFD').replace(/\p{M}/gu, '').replaceAll('đ', 'd');

/** Finds text and issues on the board and brings them into view one after another. */
export function WhiteboardSearch({
    elements,
    issues,
    onShow,
    onClose,
}: {
    elements: WhiteboardElement[];
    issues: Map<number, WhiteboardIssue>;
    onShow: (el: WhiteboardElement) => void;
    onClose: () => void;
}) {
    const { t } = useTranslation();
    const [query, setQuery] = useState('');
    const [index, setIndex] = useState(-1);
    const find = (value: string) => {
        const wanted = plain(value.trim());
        if (!wanted) return [];
        return inReadingOrder(
            elements.filter((el) => {
                const issue = issues.get(el.linked_issue_id ?? 0);
                return plain([textOf(el), el.href, el.issue_key, issue?.summary].filter(Boolean).join('\n')).includes(
                    wanted,
                );
            }),
        );
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
    const found = useMemo(() => find(query), [query, elements, issues]);
    const go = (step: number) => {
        if (found.length === 0) return;
        const next = (index + step + found.length) % found.length;
        setIndex(next);
        onShow(found[next]);
    };
    return (
        <div role="search" className={cn(FLOATING_BAR, 'w-80 max-w-full pl-2.5')} data-testid="whiteboard-search">
            <Search className="h-4 w-4 shrink-0 text-[var(--text-muted)]" />
            <input
                autoFocus
                value={query}
                placeholder={t('whiteboardHub.findPlaceholder')}
                aria-label={t('whiteboardHub.findPlaceholder')}
                className="min-w-0 flex-1 bg-transparent px-1 text-sm outline-none"
                onChange={(event) => {
                    const matches = find(event.target.value);
                    setQuery(event.target.value);
                    setIndex(matches.length > 0 ? 0 : -1);
                    if (matches.length > 0) onShow(matches[0]);
                }}
                onKeyDown={(event) => {
                    event.stopPropagation();
                    if (event.key === 'Enter') {
                        event.preventDefault();
                        go(event.shiftKey ? -1 : 1);
                    }
                    if (event.key === 'Escape') onClose();
                }}
            />
            {query.trim() && (
                <span className="shrink-0 px-1 text-xs text-[var(--text-muted)] tabular-nums" role="status">
                    {found.length === 0 ? '0' : `${Math.min(index + 1, found.length)}/${found.length}`}
                </span>
            )}
            <FloatingButton
                icon={ChevronUp}
                side="bottom"
                label={t('whiteboardHub.findPrevious')}
                shortcut="Shift+Enter"
                disabled={found.length === 0}
                onClick={() => go(-1)}
            />
            <FloatingButton
                icon={ChevronDown}
                side="bottom"
                label={t('whiteboardHub.findNext')}
                shortcut="Enter"
                disabled={found.length === 0}
                onClick={() => go(1)}
            />
            <FloatingButton icon={X} side="bottom" label={t('common.close')} shortcut="Esc" onClick={onClose} />
        </div>
    );
}
