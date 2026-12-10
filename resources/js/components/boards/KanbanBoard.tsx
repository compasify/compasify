import {
    closestCorners,
    DndContext,
    type DragEndEvent,
    DragOverlay,
    type DragStartEvent,
    KeyboardSensor,
    PointerSensor,
    useSensor,
    useSensors,
} from '@dnd-kit/core';
import { sortableKeyboardCoordinates } from '@dnd-kit/sortable';
import { router } from '@inertiajs/react';
import { useEcho, useEchoPresence } from '@laravel/echo-react';
import { ChevronDown, ChevronRight } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { useTranslation } from '@/i18n';
import { buildJsonHeaders } from '@/lib/http';
import type {
    AvailableTransitionDto,
    BoardColumnDto,
    BoardDto,
    BoardIssueDto,
    BoardMetadata,
    BoardPermissions,
} from '@/types/board';
import type { PresenceMember } from '@/types/issue';
import { BoardColumn } from './BoardColumn';
import { IssueCard } from './IssueCard';
import { TransitionScreenModal, type TransitionSubmitPayload } from './TransitionScreenModal';

interface SwimlaneGroup {
    id: string;
    title: string;
    issues: BoardIssueDto[];
}

export function KanbanBoard({
    projectId,
    board,
    columns,
    initialIssues,
    querySwimlanes,
    metadata,
    permissions,
    onSelectIssue,
    onError,
}: {
    projectId: number;
    board: BoardDto;
    columns: BoardColumnDto[];
    initialIssues: BoardIssueDto[];
    querySwimlanes: { name: string; issue_ids: number[] }[];
    metadata: BoardMetadata;
    permissions: BoardPermissions;
    onSelectIssue: (issue: BoardIssueDto) => void;
    onError?: (msg: string) => void;
}) {
    const { t } = useTranslation();
    const [issues, setIssues] = useState<BoardIssueDto[]>(initialIssues);
    const [activeIssue, setActiveIssue] = useState<BoardIssueDto | null>(null);
    const [collapsedLanes, setCollapsedLanes] = useState<Record<string, boolean>>({});

    // Transition Screen state when a drag triggers a transition requiring screen fields
    const [pendingMove, setPendingMove] = useState<{
        issue: BoardIssueDto;
        targetStatusId: number;
        prevIssueId: number | null;
        nextIssueId: number | null;
        transition: AvailableTransitionDto;
    } | null>(null);
    const [transitionErr, setTransitionErr] = useState<string | null>(null);
    const [submittingTransition, setSubmittingTransition] = useState(false);

    useEffect(() => {
        setIssues(initialIssues);
    }, [initialIssues]);

    // Real-time board synchronization over Echo
    useEcho(`projects.${projectId}.board`, ['BoardCardMoved', 'SprintUpdated'], () => {
        router.reload({
            only: ['issues', 'activeSprint', 'querySwimlanes'],
        });
    });

    const { channel } = useEchoPresence(`projects.${projectId}.board`);
    const [viewers, setViewers] = useState<PresenceMember[]>([]);
    useEffect(() => {
        const ch = channel();
        if (!ch) return;
        ch.here((initial: PresenceMember[]) => setViewers(initial))
            .joining((member: PresenceMember) =>
                setViewers((prev) => (prev.some((m) => String(m.id) === String(member.id)) ? prev : [...prev, member])),
            )
            .leaving((member: PresenceMember) =>
                setViewers((prev) => prev.filter((m) => String(m.id) !== String(member.id))),
            );
    }, [channel]);

    const sensors = useSensors(
        useSensor(PointerSensor, { activationConstraint: { distance: 6 } }),
        useSensor(KeyboardSensor, { coordinateGetter: sortableKeyboardCoordinates }),
    );

    const statusToColumnId = useMemo(() => {
        const map = new Map<number, number>();
        for (const col of columns) {
            for (const sid of col.status_ids) {
                map.set(sid, col.id);
            }
        }
        return map;
    }, [columns]);

    const swimlanes = useMemo<SwimlaneGroup[]>(() => {
        if (board.swimlane_by === 'none') {
            return [{ id: 'all', title: '', issues }];
        }
        if (board.swimlane_by === 'epic') {
            const groups = new Map<string, SwimlaneGroup>();
            for (const iss of issues) {
                const key = iss.epic ? `epic-${iss.epic.id}` : 'no-epic';
                const title = iss.epic ? `${iss.epic.key} · ${iss.epic.summary}` : t('m2.board.noEpicLane');
                const existing = groups.get(key) ?? { id: key, title, issues: [] };
                existing.issues.push(iss);
                groups.set(key, existing);
            }
            return Array.from(groups.values());
        }
        if (board.swimlane_by === 'assignee') {
            const groups = new Map<string, SwimlaneGroup>();
            for (const iss of issues) {
                const key = iss.assignee ? `user-${iss.assignee.id}` : 'unassigned';
                const title = iss.assignee ? iss.assignee.name : t('m2.board.unassignedLane');
                const existing = groups.get(key) ?? { id: key, title, issues: [] };
                existing.issues.push(iss);
                groups.set(key, existing);
            }
            return Array.from(groups.values());
        }
        if (board.swimlane_by === 'priority') {
            const groups = new Map<string, SwimlaneGroup>();
            const sorted = [...issues].sort((a, b) => a.priority.rank - b.priority.rank);
            for (const iss of sorted) {
                const key = `prio-${iss.priority.id}`;
                const existing = groups.get(key) ?? { id: key, title: iss.priority.name, issues: [] };
                existing.issues.push(iss);
                groups.set(key, existing);
            }
            return Array.from(groups.values());
        }
        if (board.swimlane_by === 'stories') {
            const groups = new Map<string, SwimlaneGroup>();
            for (const iss of issues) {
                const isSub = iss.issue_type.is_subtask || iss.issue_type.hierarchy_level === 0;
                const key = isSub && iss.parent_id ? `story-${iss.parent_id}` : `story-${iss.id}`;
                const title = isSub && iss.parent_id ? `Parent #${iss.parent_id}` : `${iss.key} · ${iss.summary}`;
                const existing = groups.get(key) ?? { id: key, title, issues: [] };
                existing.issues.push(iss);
                groups.set(key, existing);
            }
            return Array.from(groups.values());
        }
        if (board.swimlane_by === 'query') {
            const assigned = new Set<number>();
            const lanes: SwimlaneGroup[] = [];
            for (const qLane of querySwimlanes) {
                const laneIssues = issues.filter((i) => qLane.issue_ids.includes(i.id));
                for (const i of laneIssues) assigned.add(i.id);
                lanes.push({ id: `q-${qLane.name}`, title: qLane.name, issues: laneIssues });
            }
            const rest = issues.filter((i) => !assigned.has(i.id));
            if (rest.length > 0) {
                lanes.push({ id: 'q-other', title: t('m2.board.otherLane'), issues: rest });
            }
            return lanes;
        }
        return [{ id: 'all', title: '', issues }];
    }, [board.swimlane_by, issues, querySwimlanes, t]);

    const columnTotals = useMemo(() => {
        const counts = new Map<number, number>();
        for (const col of columns) counts.set(col.id, 0);
        for (const iss of issues) {
            const cid = statusToColumnId.get(iss.status_id);
            if (cid !== undefined) {
                counts.set(cid, (counts.get(cid) ?? 0) + 1);
            }
        }
        return counts;
    }, [columns, issues, statusToColumnId]);

    const handleDragStart = (event: DragStartEvent) => {
        const iss = event.active.data.current?.issue as BoardIssueDto | undefined;
        if (iss) setActiveIssue(iss);
    };

    const persistRankAndStatus = async (
        dragged: BoardIssueDto,
        targetStatusId: number | null,
        prevIssueId: number | null,
        nextIssueId: number | null,
        extra?: TransitionSubmitPayload,
    ) => {
        const snapshot = issues;
        try {
            const res = await fetch(`/issues/${dragged.id}/rank`, {
                method: 'PATCH',
                headers: buildJsonHeaders(),
                body: JSON.stringify({
                    target_status_id: targetStatusId,
                    prev_issue_id: prevIssueId,
                    next_issue_id: nextIssueId,
                    ...extra,
                }),
            });

            if (res.ok) {
                setPendingMove(null);
                setTransitionErr(null);
                router.reload({ only: ['issues', 'querySwimlanes'] });
                return;
            }

            const body = (await res.json().catch(() => ({}))) as {
                message?: string;
                error?: string;
                requires_screen?: boolean;
                transition_fields?: AvailableTransitionDto['transition_fields'];
                requires_comment?: boolean;
            };
            setIssues(snapshot);

            if (res.status === 422 && body.requires_screen && targetStatusId) {
                const matched = dragged.available_transitions.find((tr) => tr.to_status_id === targetStatusId) ?? {
                    id: extra?.transition_id ?? 0,
                    workflow_id: 0,
                    name: metadata.statuses.find((s) => s.id === targetStatusId)?.name ?? 'Transition',
                    description: null,
                    from_status_id: dragged.status_id,
                    to_status_id: targetStatusId,
                    to_status: metadata.statuses.find((s) => s.id === targetStatusId) ?? dragged.status,
                    allowed: true,
                    denial_reason: null,
                    transition_fields: body.transition_fields ?? [],
                    requires_comment: Boolean(body.requires_comment),
                    requires_screen: true,
                };
                setPendingMove({
                    issue: dragged,
                    targetStatusId,
                    prevIssueId,
                    nextIssueId,
                    transition: matched,
                });
                setTransitionErr(extra ? body.message || 'Please complete required fields.' : null);
                return;
            }

            onError?.(body.message || body.error || 'Unable to move issue.');
        } catch {
            setIssues(snapshot);
            onError?.('Network error while moving issue.');
        }
    };

    const handleDragEnd = (event: DragEndEvent) => {
        setActiveIssue(null);
        const { active, over } = event;
        if (!over) return;

        const dragged = active.data.current?.issue as BoardIssueDto | undefined;
        if (!dragged) return;

        const overId = String(over.id);
        let targetCol: BoardColumnDto | undefined;
        let overIssue: BoardIssueDto | undefined;

        if (overId.startsWith('col-')) {
            const parts = overId.split('-');
            const colId = Number(parts[1]);
            targetCol = columns.find((c) => c.id === colId);
        } else if (overId.startsWith('issue-')) {
            const targetIssueId = Number(overId.replace('issue-', ''));
            overIssue = issues.find((i) => i.id === targetIssueId);
            if (overIssue) {
                const colId = statusToColumnId.get(overIssue.status_id);
                targetCol = columns.find((c) => c.id === colId);
            }
        }

        if (!targetCol || targetCol.status_ids.length === 0) return;

        const sourceColId = statusToColumnId.get(dragged.status_id);
        const targetStatusId =
            sourceColId === targetCol.id
                ? dragged.status_id
                : (dragged.available_transitions.find((tr) => targetCol.status_ids.includes(tr.to_status_id))
                      ?.to_status_id ?? targetCol.status_ids[0]);

        if (targetStatusId !== dragged.status_id && !permissions.canTransition) {
            onError?.('You do not have permission to transition issues.');
            return;
        }

        const colIssues = issues.filter(
            (i) => i.id !== dragged.id && statusToColumnId.get(i.status_id) === targetCol.id,
        );

        let insertIndex = colIssues.length;
        if (overIssue && overIssue.id !== dragged.id) {
            const idx = colIssues.findIndex((i) => i.id === overIssue.id);
            if (idx >= 0) insertIndex = idx;
        }

        const prevIssueId = insertIndex > 0 ? colIssues[insertIndex - 1].id : null;
        const nextIssueId = insertIndex < colIssues.length ? colIssues[insertIndex].id : null;

        if (targetStatusId === dragged.status_id && overIssue?.id === dragged.id) return;

        // Check client-side if transition requires screen before optimistic move
        if (targetStatusId !== dragged.status_id) {
            const matchedTransition = dragged.available_transitions.find((tr) => tr.to_status_id === targetStatusId);
            if (matchedTransition && !matchedTransition.allowed) {
                onError?.(matchedTransition.denial_reason || 'Transition is blocked by workflow conditions.');
                return;
            }
            if (matchedTransition && matchedTransition.requires_screen) {
                setPendingMove({
                    issue: dragged,
                    targetStatusId,
                    prevIssueId,
                    nextIssueId,
                    transition: matchedTransition,
                });
                setTransitionErr(null);
                return;
            }
        }

        // Optimistic update
        const targetStatusObj = metadata.statuses.find((s) => s.id === targetStatusId) ?? dragged.status;
        setIssues((prev) => {
            const without = prev.filter((i) => i.id !== dragged.id);
            const updatedCard: BoardIssueDto = {
                ...dragged,
                status_id: targetStatusId,
                status: targetStatusObj,
            };
            if (nextIssueId !== null) {
                const idx = without.findIndex((i) => i.id === nextIssueId);
                if (idx >= 0) {
                    without.splice(idx, 0, updatedCard);
                    return without;
                }
            }
            return [...without, updatedCard];
        });

        void persistRankAndStatus(
            dragged,
            targetStatusId !== dragged.status_id ? targetStatusId : null,
            prevIssueId,
            nextIssueId,
        );
    };

    const canDrag = permissions.canEdit || permissions.canTransition;

    return (
        <div className="space-y-4">
            {viewers.length > 0 && (
                <div className="flex items-center justify-end gap-2 text-xs text-[var(--text-muted)]">
                    <span>{t('m2.board.liveViewers')}:</span>
                    <div className="flex items-center -space-x-1.5">
                        {viewers.slice(0, 6).map((m) => (
                            <Avatar
                                key={String(m.id)}
                                className="h-6 w-6 ring-2 ring-[var(--bg-canvas)]"
                                title={m.name}
                            >
                                {m.avatar_url && <AvatarImage src={m.avatar_url} alt={m.name} />}
                                <AvatarFallback className="text-[10px] bg-[var(--accent-primary)] text-white">
                                    {m.name.slice(0, 2).toUpperCase()}
                                </AvatarFallback>
                            </Avatar>
                        ))}
                    </div>
                </div>
            )}

            <DndContext
                sensors={sensors}
                collisionDetection={closestCorners}
                onDragStart={handleDragStart}
                onDragEnd={handleDragEnd}
            >
                <div className="space-y-5">
                    {swimlanes.map((lane) => {
                        const isCollapsed = collapsedLanes[lane.id] ?? false;
                        return (
                            <div key={lane.id} className="space-y-2">
                                {board.swimlane_by !== 'none' && (
                                    <button
                                        type="button"
                                        onClick={() =>
                                            setCollapsedLanes((prev) => ({ ...prev, [lane.id]: !isCollapsed }))
                                        }
                                        className="flex w-full items-center gap-2 rounded-md bg-[var(--bg-subtle)]/70 px-3 py-1.5 text-left text-xs font-semibold text-[var(--text-primary)] hover:bg-[var(--bg-hover)] cursor-pointer"
                                    >
                                        {isCollapsed ? (
                                            <ChevronRight className="h-3.5 w-3.5" />
                                        ) : (
                                            <ChevronDown className="h-3.5 w-3.5" />
                                        )}
                                        <span>{lane.title}</span>
                                        <span className="text-[var(--text-muted)]">({lane.issues.length})</span>
                                    </button>
                                )}

                                {!isCollapsed && (
                                    <div className="flex overflow-x-auto pb-2" style={{ gap: 'var(--density-gap)' }}>
                                        {columns.map((col) => {
                                            const colIssues = lane.issues.filter((i) =>
                                                col.status_ids.includes(i.status_id),
                                            );
                                            return (
                                                <BoardColumn
                                                    key={`${lane.id}-${col.id}`}
                                                    column={col}
                                                    droppableId={`col-${col.id}-${lane.id}`}
                                                    issues={colIssues}
                                                    totalColumnCount={columnTotals.get(col.id) ?? 0}
                                                    cardLayout={board.card_layout}
                                                    canDrag={canDrag}
                                                    onSelectIssue={onSelectIssue}
                                                />
                                            );
                                        })}
                                    </div>
                                )}
                            </div>
                        );
                    })}
                </div>

                <DragOverlay>
                    {activeIssue ? <IssueCard issue={activeIssue} layout={board.card_layout} isOverlay /> : null}
                </DragOverlay>
            </DndContext>

            <TransitionScreenModal
                open={Boolean(pendingMove)}
                onOpenChange={(open) => {
                    if (!open) {
                        setPendingMove(null);
                        setTransitionErr(null);
                    }
                }}
                issueKey={pendingMove?.issue.key ?? ''}
                transition={pendingMove?.transition ?? null}
                metadata={metadata}
                submitting={submittingTransition}
                error={transitionErr}
                onSubmit={(payload) => {
                    if (!pendingMove) return;
                    setSubmittingTransition(true);
                    void persistRankAndStatus(
                        pendingMove.issue,
                        pendingMove.targetStatusId,
                        pendingMove.prevIssueId,
                        pendingMove.nextIssueId,
                        payload,
                    ).finally(() => setSubmittingTransition(false));
                }}
            />
        </div>
    );
}
