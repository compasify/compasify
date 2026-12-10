import { useDroppable } from '@dnd-kit/core';
import { SortableContext, verticalListSortingStrategy } from '@dnd-kit/sortable';
import { AlertCircle } from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { useTranslation } from '@/i18n';
import type { BoardCardLayout, BoardColumnDto, BoardIssueDto } from '@/types/board';
import { IssueCard } from './IssueCard';

export function BoardColumn({
    column,
    droppableId,
    issues,
    totalColumnCount,
    cardLayout,
    canDrag,
    onSelectIssue,
}: {
    column: BoardColumnDto;
    droppableId: string;
    issues: BoardIssueDto[];
    totalColumnCount: number;
    cardLayout: BoardCardLayout;
    canDrag: boolean;
    onSelectIssue: (issue: BoardIssueDto) => void;
}) {
    const { t } = useTranslation();
    const { setNodeRef, isOver } = useDroppable({
        id: droppableId,
        data: {
            type: 'column',
            column,
        },
    });

    const exceedsMax = column.max_wip !== null && totalColumnCount > column.max_wip;
    const belowMin = column.min_wip !== null && totalColumnCount < column.min_wip;
    const wipViolated = exceedsMax || belowMin;

    return (
        <div
            data-testid={`board-column-${column.id}`}
            className={`flex min-w-[272px] flex-1 flex-col rounded-xl border p-2.5 transition-colors ${
                exceedsMax
                    ? 'border-[var(--danger-fg)] bg-[var(--danger-fg)]/5'
                    : belowMin
                      ? 'border-amber-500/70 bg-amber-500/5'
                      : isOver
                        ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)]/30'
                        : 'border-[var(--border-default)] bg-[var(--bg-surface)]'
            }`}
        >
            <div className="mb-2.5 flex items-center justify-between gap-2 px-1">
                <div className="flex items-center gap-2 min-w-0">
                    <h3 className="truncate text-xs font-bold uppercase tracking-wider text-[var(--text-secondary)]">
                        {column.name}
                    </h3>
                    <Badge
                        variant={exceedsMax ? 'danger' : belowMin ? 'warning' : 'outline'}
                        className="text-[10px] px-1.5 py-0"
                        data-testid={`column-count-${column.id}`}
                    >
                        {totalColumnCount}
                        {column.max_wip !== null ? ` / ${column.max_wip}` : ''}
                    </Badge>
                </div>

                {wipViolated && (
                    <span
                        data-testid={`column-wip-warning-${column.id}`}
                        className={`inline-flex items-center gap-1 text-[10px] font-semibold ${
                            exceedsMax ? 'text-[var(--danger-fg)]' : 'text-amber-600 dark:text-amber-400'
                        }`}
                        title={
                            exceedsMax
                                ? t('m2.board.wipMaxWarning', { max: column.max_wip ?? 0 })
                                : t('m2.board.wipMinWarning', { min: column.min_wip ?? 0 })
                        }
                    >
                        <AlertCircle className="h-3.5 w-3.5" />
                        <span>
                            {exceedsMax
                                ? t('m2.board.wipMaxWarning', { max: column.max_wip ?? 0 })
                                : t('m2.board.wipMinWarning', { min: column.min_wip ?? 0 })}
                        </span>
                    </span>
                )}
            </div>

            <SortableContext items={issues.map((i) => `issue-${i.id}`)} strategy={verticalListSortingStrategy}>
                <div
                    ref={setNodeRef}
                    className="flex flex-1 flex-col min-h-[96px]"
                    style={{ gap: 'var(--density-gap)' }}
                >
                    {issues.map((issue) => (
                        <IssueCard
                            key={issue.id}
                            issue={issue}
                            layout={cardLayout}
                            disabled={!canDrag}
                            onSelect={onSelectIssue}
                        />
                    ))}
                </div>
            </SortableContext>
        </div>
    );
}
