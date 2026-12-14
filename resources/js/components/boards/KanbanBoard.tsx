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
import { Link, router } from '@inertiajs/react';
import { useEcho } from '@laravel/echo-react';
import { ChevronDown, ChevronRight, ChevronsDownUp, ChevronsUpDown, Plus } from 'lucide-react';
import { type CSSProperties, Fragment, useMemo, useState } from 'react';
import { toast } from 'sonner';
import { IssueTypeIcon, PriorityIcon } from '@/components/icons/JiraIcons';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { useTranslation } from '@/i18n';
import { buildJsonHeaders } from '@/lib/http';
import type {
    AvailableTransitionDto,
    BoardColumnDto,
    BoardIssueDto,
    BoardMetadata,
    BoardPermissions,
    ExtendedBoardCardLayout,
} from '@/types/board';
import { BoardColumn, BoardColumnHeader, type ColumnCreateConfig, type ColumnMenuAction } from './BoardColumn';
import { AddColumnButton, DeleteColumnDialog, DeleteIssueDialog } from './BoardColumnDialogs';
import {
    type BoardFilters,
    type BoardGroupBy,
    type BoardScrollMode,
    type ColumnWidthMode,
    daysSince,
    initials,
    issuesWithRankPreview,
    matchesFilters,
    previewBoardRank,
    readWipLimits,
    resolveBoardTransition,
    typesForCreationLane,
} from './boardView';
import { IssueCard, type IssueCardActions } from './IssueCard';
import type { CardAction } from './IssueCardMenu';
import { TransitionScreenModal, type TransitionSubmitPayload } from './TransitionScreenModal';
import { matchesVersion, type VersionSelection } from './VersionFilter';

interface SwimlaneGroup {
    id: string;
    title: string;
    issues: BoardIssueDto[];
    icon?: React.ReactNode;
    createDefaults?: Record<string, unknown>;
    creationTypeId?: number;
}

export function KanbanBoard({
    projectId,
    projectKey,
    projectName,
    columns: configuredColumns,
    columnsFingerprint,
    initialIssues,
    statusTotals,
    querySwimlanes,
    metadata,
    creationTypes,
    permissions,
    canManageSchemes,
    groupBy,
    cardLayout,
    hideDoneDays = null,
    columnMode = 'fixed',
    scrollMode = 'board',
    filters,
    version = 'all',
    collapsedColumns,
    currentUserId,
    onToggleColumn,
    onSelectIssue,
    onCreateIssue,
    onError,
}: {
    projectId: number;
    projectKey: string;
    projectName: string;
    columns: BoardColumnDto[];
    columnsFingerprint: string;
    initialIssues: BoardIssueDto[];
    statusTotals?: Record<number, number>;
    querySwimlanes: { name: string; issue_ids: number[] }[];
    metadata: BoardMetadata;
    creationTypes: BoardMetadata['issueTypes'];
    permissions: BoardPermissions;
    canManageSchemes: boolean;
    groupBy: BoardGroupBy;
    cardLayout: ExtendedBoardCardLayout;
    hideDoneDays?: number | null;
    columnMode?: ColumnWidthMode;
    scrollMode?: BoardScrollMode;
    filters: BoardFilters;
    version?: VersionSelection;
    collapsedColumns: string[];
    currentUserId: number | null;
    onToggleColumn: (columnName: string) => void;
    onSelectIssue: (issue: BoardIssueDto) => void;
    onCreateIssue?: (payload: Record<string, unknown>, onCreated: () => void) => Promise<void>;
    onError?: (msg: string) => void;
}) {
    const { t } = useTranslation();
    const baseIssues = initialIssues;
    const [rankPreview, setRankPreview] = useState<ReturnType<typeof previewBoardRank> | null>(null);
    const issues = issuesWithRankPreview(baseIssues, rankPreview);
    const [activeIssue, setActiveIssue] = useState<BoardIssueDto | null>(null);
    const [selectedIds, setSelectedIds] = useState(new Set<number>());
    const [movingGroup, setMovingGroup] = useState(false);
    const [collapsedLanes, setCollapsedLanes] = useState<Record<string, boolean>>({});
    const [limitColumn, setLimitColumn] = useState<BoardColumnDto | null>(null);
    const [columnDialogSnapshot, setColumnDialogSnapshot] = useState('');
    const [limitMin, setLimitMin] = useState('');
    const [limitMax, setLimitMax] = useState('');
    const [deletingColumn, setDeletingColumn] = useState<BoardColumnDto | null>(null);
    const [deletingIssue, setDeletingIssue] = useState<BoardIssueDto | null>(null);

    const [pendingMove, setPendingMove] = useState<{
        issue: BoardIssueDto;
        targetStatusId: number;
        prevIssueId: number | null;
        nextIssueId: number | null;
        transition: AvailableTransitionDto;
    } | null>(null);
    const [transitionErr, setTransitionErr] = useState<string | null>(null);
    const [submittingTransition, setSubmittingTransition] = useState(false);

    useEcho(`projects.${projectId}.board`, ['BoardCardMoved', 'SprintUpdated'], () => {
        router.reload({
            only: ['issues', 'activeSprint', 'querySwimlanes', 'activeSprintCounts', 'statusTimeStats', 'statusTotals'],
        });
    });

    const sensors = useSensors(
        useSensor(PointerSensor, { activationConstraint: { distance: 6 } }),
        useSensor(KeyboardSensor, { coordinateGetter: sortableKeyboardCoordinates }),
    );

    const statusToColumnId = useMemo(() => {
        const map = new Map<number, number>();
        for (const col of configuredColumns) {
            for (const sid of col.status_ids) {
                map.set(sid, col.id);
            }
        }
        return map;
    }, [configuredColumns]);
    const columns = useMemo(
        () =>
            configuredColumns.map((column) => ({
                ...column,
                status_ids: [...new Set(column.status_ids)].filter(
                    (statusId) => statusToColumnId.get(statusId) === column.id,
                ),
            })),
        [configuredColumns, statusToColumnId],
    );

    const visibleIssues = useMemo(
        () =>
            issues.filter((i) => {
                if (!matchesFilters(i, filters) || !matchesVersion(i, version)) return false;
                if (
                    hideDoneDays !== null &&
                    hideDoneDays !== undefined &&
                    hideDoneDays > 0 &&
                    i.status.category === 'done'
                ) {
                    const doneAge = daysSince(i.resolved_at ?? i.updated_at);
                    if (doneAge >= hideDoneDays) return false;
                }
                return true;
            }),
        [issues, filters, hideDoneDays, version],
    );

    const swimlanes = useMemo<SwimlaneGroup[]>(() => {
        const groupInto = (
            keyOf: (iss: BoardIssueDto) => string,
            describe: (iss: BoardIssueDto) => Omit<SwimlaneGroup, 'id' | 'issues'>,
            source: BoardIssueDto[] = visibleIssues,
        ) => {
            const groups = new Map<string, SwimlaneGroup>();
            for (const iss of source) {
                const key = keyOf(iss);
                const existing = groups.get(key) ?? { id: key, issues: [], ...describe(iss) };
                existing.issues.push(iss);
                groups.set(key, existing);
            }
            return Array.from(groups.values());
        };
        const lastWhere = (lanes: SwimlaneGroup[], id: string) => [
            ...lanes.filter((l) => l.id !== id),
            ...lanes.filter((l) => l.id === id),
        ];

        switch (groupBy) {
            case 'epic':
                return lastWhere(
                    groupInto(
                        (iss) => (iss.epic ? `epic-${iss.epic.id}` : 'no-epic'),
                        (iss) =>
                            iss.epic
                                ? {
                                      title: `${iss.epic.key} · ${iss.epic.summary}`,
                                      icon: (
                                          <span
                                              className="h-2.5 w-2.5 rounded-sm"
                                              style={{ backgroundColor: iss.epic.color }}
                                          />
                                      ),
                                      createDefaults: { epic_id: iss.epic.id },
                                  }
                                : { title: t('agile.board.noEpicLane') },
                    ),
                    'no-epic',
                );
            case 'assignee':
                return lastWhere(
                    groupInto(
                        (iss) => (iss.assignee ? `user-${iss.assignee.id}` : 'unassigned'),
                        (iss) =>
                            iss.assignee
                                ? {
                                      title: iss.assignee.name,
                                      icon: (
                                          <Avatar className="h-5 w-5">
                                              {iss.assignee.avatar_url && <AvatarImage src={iss.assignee.avatar_url} />}
                                              <AvatarFallback className="bg-[var(--accent-primary)] text-[9px] text-white">
                                                  {initials(iss.assignee.name)}
                                              </AvatarFallback>
                                          </Avatar>
                                      ),
                                      createDefaults: { assignee_id: iss.assignee.id },
                                  }
                                : { title: t('agile.board.unassignedLane') },
                    ),
                    'unassigned',
                );
            case 'priority':
                return groupInto(
                    (iss) => `prio-${iss.priority.id}`,
                    (iss) => ({
                        title: iss.priority.name,
                        icon: <PriorityIcon slug={iss.priority.slug} color={iss.priority.color} size={14} />,
                        createDefaults: { priority_id: iss.priority.id },
                    }),
                    [...visibleIssues].sort((a, b) => a.priority.rank - b.priority.rank),
                );
            case 'issue_type':
                return groupInto(
                    (iss) => `type-${iss.issue_type.id}`,
                    (iss) => ({
                        title: iss.issue_type.name,
                        creationTypeId: iss.issue_type.id,
                        icon: (
                            <IssueTypeIcon
                                slug={iss.issue_type.slug}
                                icon={iss.issue_type.icon}
                                color={iss.issue_type.color}
                                size={14}
                            />
                        ),
                    }),
                );
            case 'stories': {
                const parentsWithChildren = new Set(
                    visibleIssues.filter((i) => i.parent_id !== null).map((i) => i.parent_id as number),
                );
                const byId = new Map(issues.map((i) => [i.id, i]));
                return lastWhere(
                    groupInto(
                        (iss) => {
                            if (iss.parent_id !== null && parentsWithChildren.has(iss.parent_id)) {
                                return `story-${iss.parent_id}`;
                            }
                            return parentsWithChildren.has(iss.id) ? `story-${iss.id}` : 'story-other';
                        },
                        (iss) => {
                            const parentId =
                                iss.parent_id !== null && parentsWithChildren.has(iss.parent_id)
                                    ? iss.parent_id
                                    : parentsWithChildren.has(iss.id)
                                      ? iss.id
                                      : null;
                            if (parentId === null) return { title: t('agile.board.otherLane') };
                            const parent = byId.get(parentId);
                            return {
                                title: parent
                                    ? `${parent.key} · ${parent.summary}`
                                    : t('agile.board.parentLane', { key: `#${parentId}` }),
                            };
                        },
                    ),
                    'story-other',
                );
            }
            case 'labels': {
                const lanes = new Map<string, SwimlaneGroup>();
                const noLabelIssues: BoardIssueDto[] = [];
                for (const iss of visibleIssues) {
                    if (iss.labels.length === 0) {
                        noLabelIssues.push(iss);
                        continue;
                    }
                    for (const lbl of iss.labels) {
                        const key = `label-${lbl.id}`;
                        const existing: SwimlaneGroup = lanes.get(key) ?? {
                            id: key,
                            title: lbl.name,
                            issues: [],
                            icon: (
                                <span
                                    className="h-2.5 w-2.5 rounded-full"
                                    style={{ backgroundColor: lbl.color || '#6B7280' }}
                                />
                            ),
                        };
                        existing.issues.push(iss);
                        lanes.set(key, existing);
                    }
                }
                const ordered = Array.from(lanes.values()).sort((a, b) => a.title.localeCompare(b.title));
                if (noLabelIssues.length > 0) {
                    ordered.push({
                        id: 'no-labels',
                        title: t('agile.board.noLabelsLane'),
                        issues: noLabelIssues,
                    });
                }
                return ordered;
            }
            case 'subtask': {
                const parentsWithSubtasks = new Set(
                    visibleIssues.filter((i) => i.parent_id !== null).map((i) => i.parent_id as number),
                );
                const byId = new Map(issues.map((i) => [i.id, i]));
                return lastWhere(
                    groupInto(
                        (iss) => {
                            if (iss.parent_id !== null) return `subtask-${iss.parent_id}`;
                            return parentsWithSubtasks.has(iss.id) ? `subtask-${iss.id}` : 'subtask-other';
                        },
                        (iss) => {
                            const parentId =
                                iss.parent_id !== null
                                    ? iss.parent_id
                                    : parentsWithSubtasks.has(iss.id)
                                      ? iss.id
                                      : null;
                            if (parentId === null) return { title: t('agile.board.otherSubtaskLane') };
                            const parent = byId.get(parentId);
                            return {
                                title: parent
                                    ? `${parent.key} · ${parent.summary}`
                                    : t('agile.board.parentLane', { key: `#${parentId}` }),
                            };
                        },
                    ),
                    'subtask-other',
                );
            }
            case 'team': {
                const teamMap = new Map(metadata.teams.map((tm) => [tm.id, tm]));
                return lastWhere(
                    groupInto(
                        (iss) => (iss.team_id ? `team-${iss.team_id}` : 'no-team'),
                        (iss) => {
                            const team = iss.team ?? (iss.team_id ? teamMap.get(iss.team_id) : undefined);
                            return team
                                ? {
                                      title: team.name,
                                      icon: (
                                          <span
                                              className="h-2.5 w-2.5 rounded-full"
                                              style={{ backgroundColor: team.avatar_color || '#0C66E4' }}
                                          />
                                      ),
                                      createDefaults: { team_id: team.id },
                                  }
                                : { title: t('agile.board.noTeamLane') };
                        },
                    ),
                    'no-team',
                );
            }
            case 'project':
                return groupInto(
                    (iss) => `project-${iss.project_id ?? projectId}`,
                    () => ({
                        title: `${projectKey} · ${projectName}`,
                    }),
                );
            case 'query': {
                const assigned = new Set<number>();
                const lanes: SwimlaneGroup[] = [];
                for (const qLane of querySwimlanes) {
                    const laneIssues = visibleIssues.filter((i) => qLane.issue_ids.includes(i.id));
                    for (const i of laneIssues) assigned.add(i.id);
                    lanes.push({ id: `q-${qLane.name}`, title: qLane.name, issues: laneIssues });
                }
                const rest = visibleIssues.filter((i) => !assigned.has(i.id));
                if (rest.length > 0) {
                    lanes.push({ id: 'q-other', title: t('agile.board.otherLane'), issues: rest });
                }
                return lanes;
            }
            default:
                return [{ id: 'all', title: '', issues: visibleIssues }];
        }
    }, [groupBy, visibleIssues, issues, querySwimlanes, metadata.teams, projectId, projectKey, projectName, t]);

    const selection = new Set(visibleIssues.filter((issue) => selectedIds.has(issue.id)).map((issue) => issue.id));

    const grouped = groupBy !== 'none';
    const isMultiLane = groupBy === 'labels' || groupBy === 'query';

    const columnTotals = useMemo(() => {
        const counts = new Map<number, number>();
        for (const col of columns) {
            counts.set(
                col.id,
                col.status_ids.reduce((total, status) => total + (statusTotals?.[status] ?? 0), 0),
            );
        }
        // Reconcile locally edited visible cards with the last complete server totals.
        if (statusTotals) {
            for (const issue of initialIssues) {
                const id = statusToColumnId.get(issue.status_id);
                if (id !== undefined) counts.set(id, (counts.get(id) ?? 0) - 1);
            }
        }
        for (const iss of issues) {
            const cid = statusToColumnId.get(iss.status_id);
            if (cid !== undefined) {
                counts.set(cid, (counts.get(cid) ?? 0) + 1);
            }
        }
        return counts;
    }, [columns, initialIssues, issues, statusToColumnId, statusTotals]);

    const canAddColumn = permissions.canAdminister;
    const colTrack = columnMode === 'flexible' ? 'minmax(14rem, 1fr)' : '17rem';
    const gridStyle: CSSProperties = {
        gridTemplateColumns: [
            ...columns.map((c) => (collapsedColumns.includes(c.name) ? '2.75rem' : colTrack)),
            ...(canAddColumn ? ['2.5rem'] : []),
        ].join(' '),
    };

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
        requestedTransition?: AvailableTransitionDto,
    ) => {
        let reloading = false;
        try {
            const res = await fetch(`/issues/${dragged.id}/rank`, {
                method: 'PATCH',
                headers: buildJsonHeaders(),
                body: JSON.stringify({
                    target_status_id: targetStatusId,
                    prev_issue_id: prevIssueId,
                    next_issue_id: nextIssueId,
                    ...extra,
                    transition_id: extra?.transition_id || requestedTransition?.id || undefined,
                }),
            });

            if (res.ok) {
                setPendingMove(null);
                setTransitionErr(null);
                router.reload({
                    only: ['issues', 'querySwimlanes', 'activeSprintCounts', 'statusTimeStats', 'statusTotals'],
                    onFinish: () => setRankPreview(null),
                });
                reloading = true;
                return;
            }

            const body = (await res.json().catch(() => ({}))) as {
                message?: string;
                error?: string;
                requires_screen?: boolean;
                transition_fields?: AvailableTransitionDto['transition_fields'];
                requires_comment?: boolean;
            };
            if (res.status === 422 && body.requires_screen && targetStatusId) {
                const matched = requestedTransition ??
                    resolveBoardTransition(dragged, targetStatusId) ?? {
                        id: extra?.transition_id ?? 0,
                        workflow_id: 0,
                        name: metadata.statuses.find((s) => s.id === targetStatusId)?.name ?? t('ui.transitionAction'),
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
                    transition: {
                        ...matched,
                        requires_screen: true,
                        transition_fields: body.transition_fields ?? matched.transition_fields,
                        requires_comment: body.requires_comment ?? matched.requires_comment,
                    },
                });
                setTransitionErr(extra ? body.message || t('ui.transitionRequiredFields') : null);
                return;
            }

            onError?.(body.message || body.error || t('ui.boardMoveFailed'));
        } catch {
            onError?.(t('ui.boardMoveNetworkError'));
        } finally {
            if (!reloading) setRankPreview(null);
        }
    };

    const issuesInColumn = (columnId: number, excludeId: number) =>
        issues.filter((i) => i.id !== excludeId && statusToColumnId.get(i.status_id) === columnId);

    const applyOptimisticMove = (dragged: BoardIssueDto, targetStatusId: number, nextIssueId: number | null) => {
        const targetStatusObj = metadata.statuses.find((s) => s.id === targetStatusId) ?? dragged.status;
        const moved = { ...dragged, status_id: targetStatusId, status: targetStatusObj };
        setRankPreview(previewBoardRank(baseIssues, moved, nextIssueId));
    };

    const moveIssue = (
        dragged: BoardIssueDto,
        targetStatusId: number,
        prevIssueId: number | null,
        nextIssueId: number | null,
        requestedTransition?: AvailableTransitionDto,
    ) => {
        if (rankPreview || movingGroup || pendingMove || submittingTransition) return;
        if (targetStatusId !== dragged.status_id || requestedTransition) {
            if (!permissions.canTransition) {
                onError?.(t('agile.board.noPermissionTransition'));
                return;
            }
            const matchedTransition = requestedTransition ?? resolveBoardTransition(dragged, targetStatusId);
            if (matchedTransition && !matchedTransition.allowed) {
                onError?.(matchedTransition.denial_reason || t('ui.transitionBlocked'));
                return;
            }
            if (matchedTransition?.requires_screen) {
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
        } else if (!permissions.canEdit) return;

        applyOptimisticMove(dragged, targetStatusId, nextIssueId);
        void persistRankAndStatus(
            dragged,
            targetStatusId !== dragged.status_id || requestedTransition ? targetStatusId : null,
            prevIssueId,
            nextIssueId,
            undefined,
            requestedTransition,
        );
    };

    const handleDragEnd = (event: DragEndEvent) => {
        setActiveIssue(null);
        const { active, over } = event;
        if (!over || movingGroup || rankPreview || pendingMove || submittingTransition) return;

        const dragged = issues.find((issue) => issue.id === active.data.current?.issue?.id);
        if (!dragged) return;

        const rawOverId = String(over.id);
        const issueMarkerIdx = rawOverId.lastIndexOf('::issue-');
        const overId = issueMarkerIdx >= 0 ? rawOverId.slice(issueMarkerIdx + 2) : rawOverId;
        let targetCol: BoardColumnDto | undefined;
        let overIssue: BoardIssueDto | undefined;

        if (overId.startsWith('col-')) {
            const colId = Number(overId.split('-')[1]);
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
        const below = Boolean(
            overIssue && sourceColId === targetCol.id && issues.indexOf(overIssue) > issues.indexOf(dragged),
        );
        if (selection.size > 1 && selection.has(dragged.id)) {
            if (overIssue && selection.has(overIssue.id)) return;
            const group = issues.filter((issue) => selection.has(issue.id));
            const sameColumn = group.every((issue) => statusToColumnId.get(issue.status_id) === targetCol.id);
            const targetStatusId = sameColumn
                ? null
                : targetCol.status_ids.find((statusId) =>
                      group.every((issue) => {
                          if (issue.status_id === statusId) return permissions.canEdit;
                          if (!permissions.canTransition) return false;
                          const transition = resolveBoardTransition(issue, statusId);
                          return transition?.allowed && !transition.requires_screen;
                      }),
                  );
            if (targetStatusId === undefined || (sameColumn && !permissions.canEdit)) {
                onError?.(t('projectScheduling.groupTransitionDenied'));
                return;
            }

            const targetIssues = issues.filter(
                (issue) => !selection.has(issue.id) && statusToColumnId.get(issue.status_id) === targetCol.id,
            );
            const overIndex = overIssue ? targetIssues.findIndex((issue) => issue.id === overIssue.id) : -1;
            const insert = overIndex < 0 ? targetIssues.length : overIndex + (below ? 1 : 0);
            void moveGroup(dragged.id, group, targetStatusId, targetIssues[insert - 1]?.id, targetIssues[insert]?.id);
            return;
        }
        const targetStatusId =
            sourceColId === targetCol.id
                ? dragged.status_id
                : (targetCol.status_ids.find((id) => resolveBoardTransition(dragged, id)?.allowed) ??
                  targetCol.status_ids.find((id) => resolveBoardTransition(dragged, id)) ??
                  targetCol.status_ids[0]);

        const colIssues = issuesInColumn(targetCol.id, dragged.id);
        let insertIndex = colIssues.length;
        if (overIssue && overIssue.id !== dragged.id) {
            const idx = colIssues.findIndex((i) => i.id === overIssue.id);
            if (idx >= 0) insertIndex = idx + (below ? 1 : 0);
        }

        const prevIssueId = insertIndex > 0 ? colIssues[insertIndex - 1].id : null;
        const nextIssueId = insertIndex < colIssues.length ? colIssues[insertIndex].id : null;

        if (targetStatusId === dragged.status_id && overIssue?.id === dragged.id) return;

        moveIssue(dragged, targetStatusId, prevIssueId, nextIssueId);
    };

    const patchIssue = async (issue: BoardIssueDto, payload: Record<string, unknown>) => {
        const err = await sendJson(`/issues/${issue.id}`, 'PATCH', payload);
        if (err) onError?.(err);
        else toast.success(t('agile.board.updated', { key: issue.key }));
        reloadBoard();
    };

    const sendJson = async (
        url: string,
        method: string,
        payload?: unknown,
        columnsSnapshot?: string,
    ): Promise<string | null> => {
        try {
            const headers = buildJsonHeaders();
            if (columnsSnapshot !== undefined) headers['X-Board-Columns-Fingerprint'] = columnsSnapshot;
            const res = await fetch(url, {
                method,
                headers,
                body: payload === undefined ? undefined : JSON.stringify(payload),
            });
            if (res.ok) return null;
            if (res.status === 409 && columnsSnapshot !== undefined) {
                setLimitColumn(null);
                reloadBoard();
                return t('agile.boardSettings.concurrentChange');
            }
            const body = (await res.json().catch(() => ({}))) as {
                message?: string;
                error?: string;
                errors?: Record<string, string | string[]>;
            };
            const firstError = body.errors ? Object.values(body.errors)[0] : undefined;
            return (
                (Array.isArray(firstError) ? firstError[0] : firstError) ||
                body.message ||
                body.error ||
                t('agile.board.requestFailed')
            );
        } catch {
            return t('agile.board.requestFailed');
        }
    };

    async function moveGroup(id: number, group: BoardIssueDto[], status: number | null, prev?: number, next?: number) {
        if (group.length > 100) {
            onError?.(t('projectScheduling.moveLimit'));
            return;
        }
        setMovingGroup(true);
        const error = await sendJson(`/issues/${id}/rank`, 'PATCH', {
            issue_ids: group.map((issue) => issue.id),
            target_status_id: status,
            prev_issue_id: prev,
            next_issue_id: next,
        });
        if (error) {
            onError?.(error);
            setMovingGroup(false);
            return;
        }
        router.reload({
            only: ['issues', 'querySwimlanes', 'activeSprintCounts', 'statusTimeStats', 'statusTotals'],
            onFinish: () => setMovingGroup(false),
        });
    }

    const reloadBoard = () =>
        router.reload({
            only: [
                'issues',
                'querySwimlanes',
                'columns',
                'columnsFingerprint',
                'activeSprintCounts',
                'statusTimeStats',
                'statusTotals',
            ],
        });

    const setFlag = async (issue: BoardIssueDto, flagged: boolean) => {
        const err = await sendJson(`/issues/${issue.id}/flag`, flagged ? 'POST' : 'DELETE');
        if (err) onError?.(err);
        else toast.success(t(flagged ? 'agile.board.flagAdded' : 'agile.board.flagRemoved', { key: issue.key }));
        reloadBoard();
    };

    const deleteIssue = async (issue: BoardIssueDto) => {
        setDeletingIssue(null);
        const err = await sendJson(`/issues/${issue.id}`, 'DELETE');
        if (err) onError?.(err);
        else toast.success(t('agile.board.issueDeleted', { key: issue.key }));
        reloadBoard();
    };

    const updateColumn = async (column: BoardColumnDto, payload: Record<string, unknown>, snapshot: string) => {
        const err = await sendJson(`/projects/${projectId}/board/columns/${column.id}`, 'PATCH', payload, snapshot);
        if (err) {
            onError?.(err);
            return false;
        }
        reloadBoard();
        return true;
    };

    const addColumn = async (name: string, category: string) => {
        const err = await sendJson(`/projects/${projectId}/board/columns`, 'POST', { name, category });
        if (err) {
            onError?.(err);
            return err;
        }
        toast.success(t('agile.board.columnAdded', { name }));
        router.reload({ only: ['columns', 'columnsFingerprint', 'issues', 'metadata', 'statusTotals'] });
        return null;
    };

    const deleteColumn = async (column: BoardColumnDto, moveToColumnId: number | null) => {
        setDeletingColumn(null);
        const query = moveToColumnId ? `?move_to_column_id=${moveToColumnId}` : '';
        const err = await sendJson(
            `/projects/${projectId}/board/columns/${column.id}${query}`,
            'DELETE',
            undefined,
            columnDialogSnapshot,
        );
        if (err) {
            onError?.(err);
            return;
        }
        toast.success(t('agile.board.columnDeleted', { name: column.name }));
        reloadBoard();
    };

    const copyText = async (text: string) => {
        try {
            await navigator.clipboard.writeText(text);
            toast.success(t('agile.board.copied'));
        } catch {
            onError?.(text);
        }
    };

    const handleCardAction = (issue: BoardIssueDto, action: CardAction) => {
        switch (action.type) {
            case 'open':
                onSelectIssue(issue);
                return;
            case 'copyLink':
                void copyText(`${window.location.origin}/browse/${issue.key}`);
                return;
            case 'copyKey':
                void copyText(issue.key);
                return;
            case 'flag':
                void setFlag(issue, action.flagged);
                return;
            case 'rename':
                void patchIssue(issue, { summary: action.summary });
                return;
            case 'delete':
                setDeletingIssue(issue);
                return;
            case 'editSummary':
                return;
            case 'assign': {
                if (action.userId === issue.assignee_id) return;
                void patchIssue(issue, { assignee_id: action.userId });
                return;
            }
            case 'priority': {
                const priority = metadata.priorities.find((p) => p.id === action.priorityId);
                if (!priority || priority.id === issue.priority_id) return;
                void patchIssue(issue, { priority_id: priority.id });
                return;
            }
            case 'move': {
                const colId = statusToColumnId.get(issue.status_id);
                if (colId === undefined) return;
                const others = issuesInColumn(colId, issue.id);
                if (others.length === 0) return;
                if (action.where === 'top') {
                    moveIssue(issue, issue.status_id, null, others[0].id);
                } else {
                    moveIssue(issue, issue.status_id, others[others.length - 1].id, null);
                }
                return;
            }
            case 'transition': {
                const tr = action.transition;
                const targetColId = statusToColumnId.get(tr.to_status_id);
                const others = targetColId === undefined ? [] : issuesInColumn(targetColId, issue.id);
                const prev = others.length > 0 ? others[others.length - 1].id : null;
                moveIssue(issue, tr.to_status_id, prev, null, tr);
                return;
            }
        }
    };

    const saveColumns = (next: BoardColumnDto[]) => {
        router.patch(
            `/projects/${projectId}/board/settings`,
            {
                expected_columns: columnsFingerprint,
                columns: next.map((c) => ({
                    id: c.id,
                    name: c.name,
                    min_wip: c.min_wip,
                    max_wip: c.max_wip,
                    status_ids: c.status_ids,
                })),
            },
            {
                preserveScroll: true,
                onHttpException: (response) => {
                    if (response.status !== 409) return;
                    onError?.(t('agile.boardSettings.concurrentChange'));
                    reloadBoard();
                    return false;
                },
            },
        );
    };

    const handleColumnMenu = (column: BoardColumnDto, action: ColumnMenuAction) => {
        if (action === 'delete') {
            setColumnDialogSnapshot(columnsFingerprint);
            setDeletingColumn(column);
            return;
        }
        if (action === 'setLimit') {
            setColumnDialogSnapshot(columnsFingerprint);
            setLimitColumn(column);
            setLimitMin(column.min_wip !== null ? String(column.min_wip) : '');
            setLimitMax(column.max_wip !== null ? String(column.max_wip) : '');
            return;
        }
        const idx = configuredColumns.findIndex((c) => c.id === column.id);
        const target = action === 'moveLeft' ? idx - 1 : idx + 1;
        if (idx < 0 || target < 0 || target >= configuredColumns.length) return;
        const next = [...configuredColumns];
        [next[idx], next[target]] = [next[target], next[idx]];
        saveColumns(next);
    };

    const limits = readWipLimits(limitMin, limitMax);
    const limitInvalid = limits === null;

    const creatableTypes = creationTypes;
    const defaultCreateTypeId =
        (creatableTypes.find((it) => it.slug === 'task') ?? creatableTypes.find((it) => it.slug === 'story'))?.id ??
        creatableTypes[0]?.id ??
        null;

    const createConfigFor = (lane: SwimlaneGroup): ColumnCreateConfig | undefined => {
        if (!onCreateIssue || !permissions.canCreate || creatableTypes.length === 0) return undefined;
        const issueTypes = typesForCreationLane(creatableTypes, lane.creationTypeId);
        if (!issueTypes.length) return undefined;
        return {
            issueTypes,
            defaultTypeId: lane.creationTypeId ?? defaultCreateTypeId,
            onCreate: (column, summary, issueTypeId, onCreated) =>
                onCreateIssue(
                    {
                        issue_type_id: issueTypeId,
                        summary,
                        status_id: column.status_ids[0],
                        ...lane.createDefaults,
                    },
                    onCreated,
                ),
        };
    };

    const cardActions: IssueCardActions = {
        metadata,
        permissions,
        currentUserId,
        onAction: handleCardAction,
    };

    const canDrag = permissions.canEdit || permissions.canTransition;
    const allLanesCollapsed = grouped && swimlanes.every((l) => collapsedLanes[l.id]);

    return (
        <div className="space-y-2">
            {selection.size > 0 && (
                <div className="flex items-center gap-2 text-xs" role="status">
                    <span>{t('search.navigator.selectedCount', { count: selection.size })}</span>
                    <Button
                        type="button"
                        size="sm"
                        variant="ghost"
                        disabled={movingGroup}
                        onClick={() => setSelectedIds(new Set())}
                    >
                        {t('search.navigator.clearBtn')}
                    </Button>
                </div>
            )}
            {grouped && swimlanes.length > 1 && (
                <div className="flex justify-end">
                    <button
                        type="button"
                        onClick={() =>
                            setCollapsedLanes(
                                allLanesCollapsed ? {} : Object.fromEntries(swimlanes.map((l) => [l.id, true])),
                            )
                        }
                        className="inline-flex items-center gap-1.5 rounded px-2 py-1 text-xs font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] cursor-pointer"
                    >
                        {allLanesCollapsed ? (
                            <ChevronsUpDown className="h-3.5 w-3.5" />
                        ) : (
                            <ChevronsDownUp className="h-3.5 w-3.5" />
                        )}
                        {allLanesCollapsed ? t('agile.board.expandAllLanes') : t('agile.board.collapseAllLanes')}
                    </button>
                </div>
            )}

            <DndContext
                sensors={sensors}
                collisionDetection={closestCorners}
                onDragStart={handleDragStart}
                onDragEnd={handleDragEnd}
                onDragCancel={() => setActiveIssue(null)}
            >
                <div className="overflow-x-auto pb-3">
                    <div
                        className={`grid gap-x-2 ${columnMode === 'flexible' ? 'w-full' : 'w-max'} ${grouped ? 'gap-y-2' : ''}`}
                        style={gridStyle}
                        data-testid="board-grid"
                    >
                        {columns.map((col, index) => (
                            <BoardColumnHeader
                                columnsFingerprint={columnsFingerprint}
                                key={`head-${col.id}`}
                                column={col}
                                count={columnTotals.get(col.id) ?? 0}
                                collapsed={collapsedColumns.includes(col.name)}
                                index={index}
                                columnCount={columns.length}
                                canAdminister={permissions.canAdminister}
                                settingsHref={`/projects/${projectId}/board/settings`}
                                detached={grouped}
                                onToggleCollapse={() => onToggleColumn(col.name)}
                                onMenuAction={(action) => handleColumnMenu(col, action)}
                                onRename={(name, snapshot) => void updateColumn(col, { name }, snapshot)}
                            />
                        ))}
                        {canAddColumn &&
                            (canManageSchemes ? (
                                <AddColumnButton onAdd={addColumn} />
                            ) : (
                                <Link
                                    href={`/projects/${projectId}/board/settings#board-columns`}
                                    title={t('agile.board.addColumnMappingOnly')}
                                    aria-label={t('agile.board.addColumnMappingOnly')}
                                    className="flex h-10 w-10 items-center justify-center rounded-md bg-[var(--bg-surface)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                                >
                                    <Plus className="h-4 w-4" />
                                </Link>
                            ))}

                        {swimlanes.map((lane) => {
                            const isCollapsed = collapsedLanes[lane.id] ?? false;
                            return (
                                <Fragment key={lane.id}>
                                    {grouped && (
                                        <button
                                            type="button"
                                            onClick={() =>
                                                setCollapsedLanes((prev) => ({ ...prev, [lane.id]: !isCollapsed }))
                                            }
                                            style={{ gridColumn: '1 / -1' }}
                                            data-testid={`board-lane-${lane.id}`}
                                            className="sticky left-0 mt-1 flex w-fit max-w-full items-center gap-2 rounded px-1.5 py-1 text-left text-sm font-semibold text-[var(--text-primary)] hover:bg-[var(--bg-hover)] cursor-pointer"
                                        >
                                            {isCollapsed ? (
                                                <ChevronRight className="h-4 w-4 shrink-0" />
                                            ) : (
                                                <ChevronDown className="h-4 w-4 shrink-0" />
                                            )}
                                            {lane.icon}
                                            <span className="truncate">{lane.title}</span>
                                            <span className="shrink-0 rounded-full bg-[var(--bg-subtle)] px-2 py-px text-xs font-medium text-[var(--text-secondary)]">
                                                {lane.issues.length}
                                            </span>
                                        </button>
                                    )}

                                    {!isCollapsed &&
                                        columns.map((col) => (
                                            <BoardColumn
                                                key={`${lane.id}-${col.id}`}
                                                column={col}
                                                droppableId={`col-${col.id}-${lane.id}`}
                                                sortableIdPrefix={isMultiLane ? lane.id : undefined}
                                                issues={lane.issues.filter((i) => col.status_ids.includes(i.status_id))}
                                                totalColumnCount={columnTotals.get(col.id) ?? 0}
                                                cardLayout={cardLayout}
                                                scrollMode={scrollMode}
                                                canDrag={
                                                    canDrag &&
                                                    !movingGroup &&
                                                    !rankPreview &&
                                                    !pendingMove &&
                                                    !submittingTransition
                                                }
                                                collapsed={collapsedColumns.includes(col.name)}
                                                detached={grouped}
                                                onSelectIssue={onSelectIssue}
                                                cardActions={cardActions}
                                                selection={
                                                    canDrag
                                                        ? {
                                                              ids: selection,
                                                              toggle: (id, checked) => {
                                                                  if (movingGroup) return;
                                                                  const next = new Set(selection);
                                                                  if (checked) next.add(id);
                                                                  else next.delete(id);
                                                                  setSelectedIds(next);
                                                              },
                                                          }
                                                        : undefined
                                                }
                                                create={createConfigFor(lane)}
                                            />
                                        ))}
                                    {!isCollapsed && canAddColumn && <div aria-hidden="true" />}
                                </Fragment>
                            );
                        })}
                    </div>
                </div>

                <DragOverlay>
                    {activeIssue && (
                        <div>
                            {selection.size > 1 && selection.has(activeIssue.id) && (
                                <span className="rounded bg-[var(--accent-primary)] px-2 py-1 text-xs text-white">
                                    {t('agile.backlog.issuesCount', { count: selection.size })}
                                </span>
                            )}
                            <IssueCard issue={activeIssue} layout={cardLayout} isOverlay />
                        </div>
                    )}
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
                    if (!pendingMove || submittingTransition) return;
                    setSubmittingTransition(true);
                    void persistRankAndStatus(
                        pendingMove.issue,
                        pendingMove.targetStatusId,
                        pendingMove.prevIssueId,
                        pendingMove.nextIssueId,
                        payload,
                        pendingMove.transition,
                    ).finally(() => setSubmittingTransition(false));
                }}
            />

            <DeleteColumnDialog
                key={deletingColumn?.id ?? 'none'}
                column={deletingColumn}
                columns={columns}
                issueCount={deletingColumn ? (columnTotals.get(deletingColumn.id) ?? 0) : 0}
                onOpenChange={(open) => !open && setDeletingColumn(null)}
                onConfirm={(moveTo) => deletingColumn && void deleteColumn(deletingColumn, moveTo)}
            />

            <DeleteIssueDialog
                issue={deletingIssue}
                onOpenChange={(open) => !open && setDeletingIssue(null)}
                onConfirm={() => deletingIssue && void deleteIssue(deletingIssue)}
            />

            <Dialog open={limitColumn !== null} onOpenChange={(open) => !open && setLimitColumn(null)}>
                <DialogContent className="max-w-sm" data-testid="column-limit-modal">
                    <DialogHeader>
                        <DialogTitle>
                            {t('agile.board.setLimitTitle')}: {limitColumn?.name}
                        </DialogTitle>
                        <DialogDescription>{t('agile.board.setLimitHint')}</DialogDescription>
                    </DialogHeader>
                    <form
                        className="space-y-4"
                        onSubmit={(e) => {
                            e.preventDefault();
                            if (!limitColumn || !limits) return;
                            void updateColumn(limitColumn, limits, columnDialogSnapshot).then(
                                (ok) => ok && setLimitColumn(null),
                            );
                        }}
                    >
                        <div className="grid grid-cols-2 gap-3">
                            <div className="space-y-1">
                                <Label htmlFor="wip-min">{t('agile.board.minWip')}</Label>
                                <Input
                                    id="wip-min"
                                    type="number"
                                    min={0}
                                    value={limitMin}
                                    onChange={(e) => setLimitMin(e.target.value)}
                                />
                            </div>
                            <div className="space-y-1">
                                <Label htmlFor="wip-max">{t('agile.board.maxWip')}</Label>
                                <Input
                                    id="wip-max"
                                    type="number"
                                    min={0}
                                    value={limitMax}
                                    onChange={(e) => setLimitMax(e.target.value)}
                                    data-testid="column-limit-max"
                                />
                            </div>
                        </div>
                        {limitInvalid && (
                            <p className="text-xs text-[var(--danger-fg)]">{t('agile.board.limitInvalid')}</p>
                        )}
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setLimitColumn(null)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={limitInvalid}>
                                {t('common.save')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>
        </div>
    );
}
