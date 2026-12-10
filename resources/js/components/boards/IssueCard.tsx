import { useSortable } from '@dnd-kit/sortable';
import { CSS } from '@dnd-kit/utilities';
import { AlertTriangle, Calendar, GitBranch } from 'lucide-react';
import { IssueTypeIcon, PriorityIcon } from '@/components/icons/JiraIcons';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Badge } from '@/components/ui/badge';
import { useTranslation } from '@/i18n';
import type { BoardCardLayout, BoardIssueDto } from '@/types/board';

export function IssueCard({
    issue,
    layout,
    disabled = false,
    isOverlay = false,
    onSelect,
}: {
    issue: BoardIssueDto;
    layout: BoardCardLayout;
    disabled?: boolean;
    isOverlay?: boolean;
    onSelect?: (issue: BoardIssueDto) => void;
}) {
    const { t } = useTranslation();
    const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({
        id: `issue-${issue.id}`,
        data: {
            type: 'issue',
            issue,
        },
        disabled,
    });

    const style = {
        transform: CSS.Transform.toString(transform),
        transition,
        opacity: isDragging && !isOverlay ? 0.4 : 1,
        padding: 'var(--density-card-p)',
    };

    const showKey = layout.show_key !== false;
    const showAssignee = layout.show_assignee !== false;
    const showPriority = layout.show_priority !== false;
    const showPoints = layout.show_story_points !== false;
    const showLabels = layout.show_labels !== false;
    const showEpic = layout.show_epic !== false;
    const showDueDate = layout.show_due_date !== false;

    return (
        <div
            ref={setNodeRef}
            style={style}
            {...attributes}
            {...listeners}
            onClick={() => {
                if (!isDragging && onSelect) onSelect(issue);
            }}
            data-testid={`board-card-${issue.key}`}
            className={`group rounded-lg border bg-[var(--bg-canvas)] text-left shadow-xs transition-all cursor-pointer select-none ${
                isOverlay
                    ? 'border-[var(--accent-primary)] shadow-lg ring-2 ring-[var(--accent-primary)]/30'
                    : 'border-[var(--border-default)] hover:border-[var(--accent-primary)]/60 hover:bg-[var(--bg-surface)]'
            }`}
        >
            {showEpic && issue.epic && (
                <div className="mb-1.5">
                    <span
                        className="inline-flex items-center rounded px-1.5 py-0.5 text-[10px] font-semibold text-white"
                        style={{ backgroundColor: issue.epic.color || '#904EE2' }}
                    >
                        {issue.epic.summary}
                    </span>
                </div>
            )}

            <p className="text-sm font-medium text-[var(--text-primary)] line-clamp-2">{issue.summary}</p>

            {showLabels && issue.labels.length > 0 && (
                <div className="mt-2 flex flex-wrap gap-1">
                    {issue.labels.slice(0, 3).map((label) => (
                        <Badge key={label.id} variant="outline" className="text-[10px] px-1.5 py-0">
                            {label.name}
                        </Badge>
                    ))}
                </div>
            )}

            <div className="mt-2.5 flex items-center justify-between gap-2 text-xs text-[var(--text-muted)]">
                <div className="flex items-center gap-1.5 min-w-0">
                    <IssueTypeIcon
                        slug={issue.issue_type.slug}
                        icon={issue.issue_type.icon}
                        color={issue.issue_type.color}
                        size={14}
                        title={issue.issue_type.name}
                    />
                    {showKey && <span className="font-mono text-[11px] font-semibold">{issue.key}</span>}
                    {issue.is_blocked && (
                        <span
                            className="inline-flex items-center gap-0.5 rounded bg-[var(--danger-fg)]/10 px-1 py-0.5 text-[10px] font-semibold text-[var(--danger-fg)]"
                            title={t('m2.board.blocked')}
                        >
                            <AlertTriangle className="h-2.5 w-2.5" />
                        </span>
                    )}
                    {issue.subtask_count > 0 && (
                        <span
                            className="inline-flex items-center gap-0.5 text-[10px]"
                            title={t('m2.board.subtasks', { count: issue.subtask_count })}
                        >
                            <GitBranch className="h-3 w-3" />
                            <span>{issue.subtask_count}</span>
                        </span>
                    )}
                </div>

                <div className="flex items-center gap-1.5 shrink-0">
                    {showDueDate && issue.due_date && (
                        <span className="inline-flex items-center gap-0.5 text-[10px] text-[var(--text-muted)]">
                            <Calendar className="h-2.5 w-2.5" />
                            <span>{issue.due_date}</span>
                        </span>
                    )}
                    {showPriority && (
                        <PriorityIcon
                            slug={issue.priority.slug}
                            color={issue.priority.color}
                            size={14}
                            title={issue.priority.name}
                        />
                    )}
                    {showPoints && issue.story_points !== null && (
                        <span className="rounded-full bg-[var(--bg-subtle)] px-1.5 py-0.5 font-mono text-[10px] font-semibold text-[var(--text-primary)]">
                            {issue.story_points}
                        </span>
                    )}
                    {showAssignee && issue.assignee && (
                        <Avatar className="h-5 w-5" title={issue.assignee.name}>
                            {issue.assignee.avatar_url && (
                                <AvatarImage src={issue.assignee.avatar_url} alt={issue.assignee.name} />
                            )}
                            <AvatarFallback className="text-[9px] bg-[var(--accent-primary)] text-white">
                                {issue.assignee.name.slice(0, 2).toUpperCase()}
                            </AvatarFallback>
                        </Avatar>
                    )}
                </div>
            </div>
        </div>
    );
}
