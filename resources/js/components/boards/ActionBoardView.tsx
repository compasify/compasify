import { Link, router } from '@inertiajs/react';
import { useState } from 'react';
import { toast } from 'sonner';
import { IssueMenuButton } from '@/components/issues/IssueActionMenu';
import type { IssueDetailAction } from '@/components/issues/IssueDetailView';
import { useIssueActionMenu } from '@/components/issues/useIssueActionMenu';
import { Badge } from '@/components/ui/badge';
import { useTranslation } from '@/i18n';
import { buildJsonHeaders } from '@/lib/http';
import type { BoardColumnAxis, BoardIssueDto, BoardMetadata, BoardPermissions, SprintDto } from '@/types/board';
import type { BoardScrollMode } from './boardView';
import { BoardScrollArea } from './BoardScrollArea';
import { BatchedCards } from './cardBatches';

interface ActionBucket {
    id: number | null;
    label: string;
    issues: BoardIssueDto[];
}

interface ActionBoardViewProps {
    projectId: number;
    boardId: number;
    axis: Exclude<BoardColumnAxis, 'status'>;
    issues: BoardIssueDto[];
    metadata: BoardMetadata;
    permissions: BoardPermissions;
    sprints: SprintDto[];
    currentUserId: number | null;
    childTypeFor: (issue: BoardIssueDto) => number | undefined;
    onSelectIssue: (issue: BoardIssueDto, action?: IssueDetailAction) => void;
    scrollMode: BoardScrollMode;
}

export function ActionBoardView({
    projectId,
    boardId,
    axis,
    issues,
    metadata,
    permissions,
    sprints,
    currentUserId,
    childTypeFor,
    onSelectIssue,
    scrollMode,
}: ActionBoardViewProps) {
    const { t } = useTranslation();
    const { canEdit } = permissions;
    const { openMenu, menu: issueMenu } = useIssueActionMenu<BoardIssueDto>({
        projectId,
        permissions,
        options: { ...metadata, sprints },
        screenFields: metadata,
        currentUserId,
        childTypeFor,
        onChanged: () => router.reload({ only: ['issues'] }),
        onAction: (issue, action) => {
            if (action.type !== 'open' && action.type !== 'detail') return false;
            onSelectIssue(issue, action.type === 'detail' ? action.action : undefined);
            return true;
        },
    });
    const [draggingId, setDraggingId] = useState<number | null>(null);
    const [movingId, setMovingId] = useState<number | null>(null);

    const buckets: ActionBucket[] = (() => {
        if (axis === 'assignee') {
            const list: ActionBucket[] = [
                { id: null, label: t('agile.board.unassigned'), issues: issues.filter((i) => !i.assignee_id) },
            ];
            for (const u of metadata.users) {
                list.push({ id: u.id, label: u.name, issues: issues.filter((i) => i.assignee_id === u.id) });
            }
            return list;
        }
        if (axis === 'priority') {
            return metadata.priorities.map((p) => ({
                id: p.id,
                label: p.name,
                issues: issues.filter((i) => i.priority_id === p.id),
            }));
        }
        if (axis === 'fix_version') {
            const list: ActionBucket[] = [
                { id: null, label: t('common.none'), issues: issues.filter((i) => i.fix_versions.length === 0) },
            ];
            for (const v of metadata.versions) {
                list.push({
                    id: v.id,
                    label: v.name,
                    issues: issues.filter((i) => i.fix_versions.some((fv) => fv.id === v.id)),
                });
            }
            return list;
        }
        // parent
        const list: ActionBucket[] = [
            {
                id: null,
                label: t('common.none'),
                issues: issues.filter((i) => !i.parent_id && !i.epic_id),
            },
        ];
        for (const ep of metadata.epics) {
            list.push({
                id: ep.id,
                label: `${ep.key} · ${ep.summary}`,
                issues: issues.filter((i) => i.parent_id === ep.id || i.epic_id === ep.id),
            });
        }
        return list;
    })();

    const moveToBucket = async (issueId: number, targetId: number | null) => {
        if (!canEdit || movingId !== null) return;
        setMovingId(issueId);
        try {
            const res = await fetch(`/boards/${boardId}/cards/${issueId}/axis-move`, {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify({ axis, target_id: targetId }),
            });
            if (!res.ok) {
                const body = (await res.json().catch(() => null)) as { message?: string } | null;
                toast.error(body?.message ?? res.statusText);
                return;
            }
            router.reload({ only: ['issues'] });
        } finally {
            setMovingId(null);
            setDraggingId(null);
        }
    };

    const columnsScroll = scrollMode === 'column';

    return (
        <div className="flex min-h-0 flex-1 flex-col gap-2">
            <p className="text-xs text-[var(--text-muted)]">{t('planning.actionBoardHint')}</p>
            <BoardScrollArea>
                <div className={`flex w-max gap-3 ${columnsScroll ? 'h-full items-start' : ''}`}>
                    {buckets.map((bucket) => (
                        <div
                            key={String(bucket.id)}
                            data-board-column=""
                            onDragOver={(e) => {
                                if (canEdit) e.preventDefault();
                            }}
                            onDrop={(e) => {
                                e.preventDefault();
                                const dropped = Number(e.dataTransfer.getData('text/plain')) || draggingId;
                                if (dropped) void moveToBucket(dropped, bucket.id);
                            }}
                            className={`flex w-72 shrink-0 flex-col gap-2 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-3 ${columnsScroll ? 'max-h-full' : ''}`}
                        >
                            <div className="flex items-center justify-between gap-2 text-xs font-semibold text-[var(--text-secondary)]">
                                <span className="truncate">{bucket.label}</span>
                                <Badge variant="outline" className="text-[10px]">
                                    {bucket.issues.length}
                                </Badge>
                            </div>
                            <div
                                className={`min-h-16 space-y-2 ${columnsScroll ? 'overflow-y-auto scrollbar-thin' : ''}`}
                            >
                                <BatchedCards issues={bucket.issues}>
                                    {(iss) => (
                                        <div
                                            draggable={canEdit}
                                            onDragStart={(e) => {
                                                setDraggingId(iss.id);
                                                e.dataTransfer.setData('text/plain', String(iss.id));
                                            }}
                                            onContextMenu={(e) => openMenu(e, iss)}
                                            data-issue-menu-row=""
                                            className={`rounded-md border border-[var(--border-subtle)] data-[menu-open]:border-[var(--accent-primary)] bg-[var(--bg-canvas)] p-2.5 text-xs ${
                                                canEdit ? 'cursor-grab' : ''
                                            } ${movingId === iss.id ? 'opacity-50' : ''}`}
                                        >
                                            <div className="flex items-center justify-between gap-1.5">
                                                <Link
                                                    href={`/browse/${iss.key}`}
                                                    className="font-mono font-semibold text-[var(--accent-fg)] hover:underline"
                                                >
                                                    {iss.key}
                                                </Link>
                                                <Badge variant="outline" className="text-[10px]">
                                                    {iss.status.name}
                                                </Badge>
                                                <IssueMenuButton
                                                    issueKey={iss.key}
                                                    className="ml-auto"
                                                    onOpen={(e) => openMenu(e, iss)}
                                                />
                                            </div>
                                            <p className="mt-1 line-clamp-2 text-[var(--text-primary)]">
                                                {iss.summary}
                                            </p>
                                        </div>
                                    )}
                                </BatchedCards>
                            </div>
                        </div>
                    ))}
                </div>
            </BoardScrollArea>
            {issueMenu}
        </div>
    );
}
