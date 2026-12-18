import { LayoutGrid, Maximize2, Plus, ZoomIn, ZoomOut } from 'lucide-react';
import { useRef, useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';
import type { WorkflowStatusDto, WorkflowTransitionDto } from '@/types/board';

const NODE_W = 168;
const NODE_H = 60;

interface Point {
    x: number;
    y: number;
}

function ruleCountFor(tr: WorkflowTransitionDto): number {
    return (
        (Array.isArray(tr.conditions) ? tr.conditions.length : 0) +
        (Array.isArray(tr.validators) ? tr.validators.length : 0) +
        (Array.isArray(tr.post_functions) ? tr.post_functions.length : 0) +
        (tr.field_screen_id ? 1 : 0)
    );
}

function rectEdgePoint(cx: number, cy: number, tx: number, ty: number, halfW: number, halfH: number): Point {
    const dx = tx - cx;
    const dy = ty - cy;
    if (dx === 0 && dy === 0) return { x: cx, y: cy };
    const absDx = Math.abs(dx);
    const absDy = Math.abs(dy);
    const scale = absDx / halfW > absDy / halfH ? halfW / absDx : halfH / absDy;
    return { x: cx + dx * scale, y: cy + dy * scale };
}

function buildCurvedPath(
    fromNode: WorkflowStatusDto,
    toNode: WorkflowStatusDto,
    curveOffset: number,
): { d: string; mid: Point } {
    const c1x = fromNode.pos_x + NODE_W / 2;
    const c1y = fromNode.pos_y + NODE_H / 2;
    const c2x = toNode.pos_x + NODE_W / 2;
    const c2y = toNode.pos_y + NODE_H / 2;

    if (fromNode.status_id === toNode.status_id) {
        // Self-loop above right corner
        const sx = fromNode.pos_x + NODE_W - 24;
        const sy = fromNode.pos_y;
        const ex = fromNode.pos_x + NODE_W;
        const ey = fromNode.pos_y + 20;
        const d = `M ${sx} ${sy} C ${sx + 10} ${sy - 48}, ${ex + 48} ${ey - 28}, ${ex} ${ey}`;
        return { d, mid: { x: ex + 26, y: sy - 24 } };
    }

    const dx = c2x - c1x;
    const dy = c2y - c1y;
    const dist = Math.hypot(dx, dy) || 1;
    const nx = -dy / dist;
    const ny = dx / dist;

    const ctrlX = (c1x + c2x) / 2 + nx * curveOffset;
    const ctrlY = (c1y + c2y) / 2 + ny * curveOffset;

    const start = rectEdgePoint(c1x, c1y, ctrlX, ctrlY, NODE_W / 2 + 2, NODE_H / 2 + 2);
    const end = rectEdgePoint(c2x, c2y, ctrlX, ctrlY, NODE_W / 2 + 5, NODE_H / 2 + 5);

    const midX = 0.25 * start.x + 0.5 * ctrlX + 0.25 * end.x;
    const midY = 0.25 * start.y + 0.5 * ctrlY + 0.25 * end.y;

    return {
        d: `M ${start.x} ${start.y} Q ${ctrlX} ${ctrlY} ${end.x} ${end.y}`,
        mid: { x: midX, y: midY },
    };
}

export function autoLayoutWorkflowNodes(nodes: WorkflowStatusDto[]): WorkflowStatusDto[] {
    const order = { to_do: 0, in_progress: 1, done: 2 } as const;
    const buckets: Record<number, WorkflowStatusDto[]> = { 0: [], 1: [], 2: [] };
    for (const n of nodes) {
        const idx = order[n.status.category] ?? 1;
        buckets[idx].push(n);
    }

    const positioned: WorkflowStatusDto[] = [];
    let colIdx = 0;
    for (const bucketKey of [0, 1, 2]) {
        const list = buckets[bucketKey];
        if (list.length === 0) continue;
        // Put initial status first in its column
        const sorted = [...list].sort((a, b) => Number(b.is_initial) - Number(a.is_initial));
        sorted.forEach((node, rowIdx) => {
            positioned.push({
                ...node,
                pos_x: 150 + colIdx * 240,
                pos_y: 110 + rowIdx * 130,
            });
        });
        colIdx += 1;
    }
    return positioned;
}

export function WorkflowDiagramCanvas({
    nodes,
    transitions,
    selectedTransIdx,
    selectedStatusId,
    showLabels,
    canManage,
    initialCount,
    onMoveNode,
    onSelectStatus,
    onSelectTransition,
    onRemoveNode,
    onSetInitial,
    onConnectNodes,
    onAutoLayout,
}: {
    nodes: WorkflowStatusDto[];
    transitions: WorkflowTransitionDto[];
    selectedTransIdx: number | null;
    selectedStatusId: number | null;
    showLabels: boolean;
    canManage: boolean;
    initialCount: number;
    onMoveNode: (statusId: number, x: number, y: number) => void;
    onSelectStatus: (statusId: number | null) => void;
    onSelectTransition: (idx: number) => void;
    onRemoveNode: (statusId: number) => void;
    onSetInitial: (statusId: number) => void;
    onConnectNodes: (fromStatusId: number, toStatusId: number) => void;
    onAutoLayout: () => void;
}) {
    const { t } = useTranslation();
    const canvasRef = useRef<HTMLDivElement | null>(null);
    const draggingRef = useRef<{ statusId: number; offsetX: number; offsetY: number; moved: boolean } | null>(null);
    const [zoom, setZoom] = useState(1);
    const [connecting, setConnecting] = useState<{ fromStatusId: number; start: Point; current: Point } | null>(null);
    const [hoveredTargetId, setHoveredTargetId] = useState<number | null>(null);

    const initialNode = nodes.find((n) => n.is_initial) ?? null;

    // Group transitions between same unordered pair to compute clean curve offsets
    const pairTransitions = new Map<string, number[]>();
    transitions.forEach((tr, idx) => {
        if (!tr.from_status_id) return;
        const a = Math.min(tr.from_status_id, tr.to_status_id);
        const b = Math.max(tr.from_status_id, tr.to_status_id);
        const key = `${a}-${b}`;
        const list = pairTransitions.get(key) ?? [];
        list.push(idx);
        pairTransitions.set(key, list);
    });

    const getCanvasCoords = (clientX: number, clientY: number): Point => {
        const el = canvasRef.current;
        if (!el) return { x: 0, y: 0 };
        const rect = el.getBoundingClientRect();
        return {
            x: (clientX - rect.left + el.scrollLeft) / zoom,
            y: (clientY - rect.top + el.scrollTop) / zoom,
        };
    };

    const startNodePos: Point | null = initialNode
        ? { x: Math.max(24, initialNode.pos_x - 86), y: initialNode.pos_y + NODE_H / 2 }
        : null;

    const maxX = Math.max(920, ...nodes.map((n) => n.pos_x + NODE_W + 140));
    const maxY = Math.max(480, ...nodes.map((n) => n.pos_y + NODE_H + 120));

    return (
        <div className="relative flex flex-col overflow-hidden rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)]">
            {/* Canvas sub-toolbar */}
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3.5 py-2">
                <span className="text-xs text-[var(--text-muted)]">
                    {canManage ? t('agile.workflows.canvasHintManage') : t('agile.workflows.canvasHintReadonly')}
                </span>
                <div className="flex items-center gap-1.5">
                    {canManage && (
                        <Button
                            type="button"
                            size="sm"
                            variant="outline"
                            onClick={onAutoLayout}
                            data-testid="workflow-auto-layout-btn"
                            className="h-7 gap-1.5 px-2.5 text-xs"
                        >
                            <LayoutGrid className="size-3.5" />
                            <span>{t('agile.workflows.autoLayout')}</span>
                        </Button>
                    )}
                    <div className="inline-flex items-center rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)]">
                        <button
                            type="button"
                            onClick={() => setZoom((z) => Math.max(0.6, Number((z - 0.1).toFixed(1))))}
                            aria-label={t('agile.workflows.zoomOut')}
                            className="cursor-pointer p-1.5 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                        >
                            <ZoomOut className="size-3.5" />
                        </button>
                        <span className="min-w-[44px] text-center font-mono text-[11px] text-[var(--text-secondary)]">
                            {Math.round(zoom * 100)}%
                        </span>
                        <button
                            type="button"
                            onClick={() => setZoom((z) => Math.min(1.4, Number((z + 0.1).toFixed(1))))}
                            aria-label={t('agile.workflows.zoomIn')}
                            className="cursor-pointer p-1.5 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                        >
                            <ZoomIn className="size-3.5" />
                        </button>
                        <button
                            type="button"
                            onClick={() => setZoom(1)}
                            aria-label={t('agile.workflows.resetZoom')}
                            title={t('agile.workflows.resetZoom')}
                            className="cursor-pointer border-l border-[var(--border-subtle)] p-1.5 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                        >
                            <Maximize2 className="size-3.5" />
                        </button>
                    </div>
                </div>
            </div>

            {/* Scrollable dotted canvas */}
            <div
                ref={canvasRef}
                data-testid="workflow-canvas"
                onClick={() => onSelectStatus(null)}
                onPointerMove={(e) => {
                    if (connecting) {
                        const pt = getCanvasCoords(e.clientX, e.clientY);
                        setConnecting((prev) => (prev ? { ...prev, current: pt } : null));
                        return;
                    }
                    if (!draggingRef.current || !canManage) return;
                    const pt = getCanvasCoords(e.clientX, e.clientY);
                    const x = Math.max(96, Math.round(pt.x - draggingRef.current.offsetX));
                    const y = Math.max(64, Math.round(pt.y - draggingRef.current.offsetY));
                    draggingRef.current.moved = true;
                    onMoveNode(draggingRef.current.statusId, x, y);
                }}
                onPointerUp={() => {
                    if (connecting) {
                        if (hoveredTargetId && hoveredTargetId !== connecting.fromStatusId) {
                            onConnectNodes(connecting.fromStatusId, hoveredTargetId);
                        }
                        setConnecting(null);
                        setHoveredTargetId(null);
                    }
                    draggingRef.current = null;
                }}
                className="relative h-[540px] w-full overflow-auto select-none"
                style={{
                    backgroundImage: 'radial-gradient(circle, var(--border-default) 1px, transparent 1px)',
                    backgroundSize: `${20 * zoom}px ${20 * zoom}px`,
                }}
            >
                <div
                    className="relative origin-top-left"
                    style={{
                        width: maxX,
                        height: maxY,
                        transform: `scale(${zoom})`,
                    }}
                >
                    <svg className="pointer-events-none absolute inset-0 h-full w-full" width={maxX} height={maxY}>
                        <defs>
                            <marker
                                id="wf-arrow-default"
                                viewBox="0 0 10 10"
                                refX="8"
                                refY="5"
                                markerWidth="7"
                                markerHeight="7"
                                orient="auto-start-reverse"
                            >
                                <path d="M 0 1.5 L 9 5 L 0 8.5 z" fill="#626F86" />
                            </marker>
                            <marker
                                id="wf-arrow-selected"
                                viewBox="0 0 10 10"
                                refX="8"
                                refY="5"
                                markerWidth="7"
                                markerHeight="7"
                                orient="auto-start-reverse"
                            >
                                <path d="M 0 1.5 L 9 5 L 0 8.5 z" fill="#0C66E4" />
                            </marker>
                            <marker
                                id="wf-arrow-start"
                                viewBox="0 0 10 10"
                                refX="8"
                                refY="5"
                                markerWidth="7"
                                markerHeight="7"
                                orient="auto-start-reverse"
                            >
                                <path d="M 0 1.5 L 9 5 L 0 8.5 z" fill="#44546F" />
                            </marker>
                        </defs>

                        {/* Start -> Initial Status arrow */}
                        {startNodePos && initialNode && (
                            <g>
                                <circle cx={startNodePos.x} cy={startNodePos.y} r="10" fill="#44546F" />
                                <line
                                    x1={startNodePos.x + 11}
                                    y1={startNodePos.y}
                                    x2={initialNode.pos_x - 4}
                                    y2={initialNode.pos_y + NODE_H / 2}
                                    stroke="#44546F"
                                    strokeWidth={2}
                                    markerEnd="url(#wf-arrow-start)"
                                />
                                {showLabels && (
                                    <text
                                        x={(startNodePos.x + initialNode.pos_x) / 2}
                                        y={startNodePos.y - 10}
                                        textAnchor="middle"
                                        fontSize="10"
                                        fontWeight="600"
                                        fill="#626F86"
                                    >
                                        {t('agile.workflows.createTransition')}
                                    </text>
                                )}
                            </g>
                        )}

                        {/* Status -> Status curved transition arrows */}
                        {transitions.map((tr, idx) => {
                            if (!tr.from_status_id) return null;
                            const fromNode = nodes.find((n) => n.status_id === tr.from_status_id);
                            const toNode = nodes.find((n) => n.status_id === tr.to_status_id);
                            if (!fromNode || !toNode) return null;

                            const a = Math.min(tr.from_status_id, tr.to_status_id);
                            const b = Math.max(tr.from_status_id, tr.to_status_id);
                            const siblings = pairTransitions.get(`${a}-${b}`) ?? [idx];
                            const posInPair = siblings.indexOf(idx);
                            let curveOffset = 0;
                            if (siblings.length > 1) {
                                const direction = tr.from_status_id < tr.to_status_id ? 1 : -1;
                                const tier = Math.floor(posInPair / 2) + 1;
                                const sign = posInPair % 2 === 0 ? 1 : -1;
                                curveOffset = 34 * tier * sign * direction;
                            }

                            const { d } = buildCurvedPath(fromNode, toNode, curveOffset);
                            const selected = selectedTransIdx === idx;
                            return (
                                <g key={`edge-${tr.id}-${idx}`} className="pointer-events-auto cursor-pointer">
                                    {/* Wide invisible hit target for easy clicking */}
                                    <path
                                        d={d}
                                        fill="none"
                                        stroke="transparent"
                                        strokeWidth={16}
                                        onClick={(e) => {
                                            e.stopPropagation();
                                            onSelectTransition(idx);
                                        }}
                                    />
                                    <path
                                        d={d}
                                        fill="none"
                                        stroke={selected ? '#0C66E4' : '#626F86'}
                                        strokeWidth={selected ? 2.5 : 1.75}
                                        markerEnd={selected ? 'url(#wf-arrow-selected)' : 'url(#wf-arrow-default)'}
                                        onClick={(e) => {
                                            e.stopPropagation();
                                            onSelectTransition(idx);
                                        }}
                                    />
                                </g>
                            );
                        })}

                        {/* Live drag-to-connect preview arrow */}
                        {connecting && (
                            <line
                                x1={connecting.start.x}
                                y1={connecting.start.y}
                                x2={connecting.current.x}
                                y2={connecting.current.y}
                                stroke="#0C66E4"
                                strokeWidth={2}
                                strokeDasharray="5 4"
                                markerEnd="url(#wf-arrow-selected)"
                            />
                        )}
                    </svg>

                    {/* Clickable Transition Label Pills */}
                    {showLabels &&
                        transitions.map((tr, idx) => {
                            if (!tr.from_status_id) return null;
                            const fromNode = nodes.find((n) => n.status_id === tr.from_status_id);
                            const toNode = nodes.find((n) => n.status_id === tr.to_status_id);
                            if (!fromNode || !toNode) return null;

                            const a = Math.min(tr.from_status_id, tr.to_status_id);
                            const b = Math.max(tr.from_status_id, tr.to_status_id);
                            const siblings = pairTransitions.get(`${a}-${b}`) ?? [idx];
                            const posInPair = siblings.indexOf(idx);
                            let curveOffset = 0;
                            if (siblings.length > 1) {
                                const direction = tr.from_status_id < tr.to_status_id ? 1 : -1;
                                const tier = Math.floor(posInPair / 2) + 1;
                                const sign = posInPair % 2 === 0 ? 1 : -1;
                                curveOffset = 34 * tier * sign * direction;
                            }

                            const { mid } = buildCurvedPath(fromNode, toNode, curveOffset);
                            const selected = selectedTransIdx === idx;
                            const rules = ruleCountFor(tr);
                            return (
                                <button
                                    key={`label-${tr.id}-${idx}`}
                                    type="button"
                                    style={{ left: mid.x, top: mid.y }}
                                    onClick={(e) => {
                                        e.stopPropagation();
                                        onSelectTransition(idx);
                                    }}
                                    data-testid={`workflow-edge-label-${idx}`}
                                    className={`absolute -translate-x-1/2 -translate-y-1/2 cursor-pointer whitespace-nowrap rounded-full border px-2 py-0.5 text-[10px] font-medium shadow-xs transition-colors ${
                                        selected
                                            ? 'z-20 border-[var(--accent-primary)] bg-[var(--accent-primary)] text-white'
                                            : 'z-10 border-[var(--border-default)] bg-[var(--bg-elevated)] text-[var(--text-secondary)] hover:border-[var(--accent-primary)] hover:text-[var(--text-primary)]'
                                    }`}
                                >
                                    <span>{tr.name}</span>
                                    {rules > 0 && (
                                        <span
                                            className={`ml-1 rounded-full px-1 text-[9px] ${
                                                selected ? 'bg-white/25 text-white' : 'bg-[var(--bg-subtle)]'
                                            }`}
                                        >
                                            {rules}
                                        </span>
                                    )}
                                </button>
                            );
                        })}

                    {/* Status Nodes + Jira "All" Global Transition Pills */}
                    {nodes.map((node) => {
                        const globalTransIdx = transitions.findIndex(
                            (tr) => tr.from_status_id === null && tr.to_status_id === node.status_id,
                        );
                        const globalTrans = globalTransIdx >= 0 ? transitions[globalTransIdx] : null;
                        const globalSelected = globalTransIdx >= 0 && selectedTransIdx === globalTransIdx;
                        const isNodeSelected = selectedStatusId === node.status_id;
                        const isDropTarget =
                            connecting !== null &&
                            connecting.fromStatusId !== node.status_id &&
                            hoveredTargetId === node.status_id;

                        const catStyle =
                            node.status.category === 'done'
                                ? 'border-[#1F845A] bg-[#DCFFF1] text-[#1F845A] dark:bg-[#164B35] dark:text-[#7EE2B8]'
                                : node.status.category === 'in_progress'
                                  ? 'border-[#0C66E4] bg-[#E9F2FF] text-[#0C66E4] dark:bg-[#09326C] dark:text-[#85B8FF]'
                                  : 'border-[#626F86] bg-[#F1F2F4] text-[#44546F] dark:bg-[#2C333A] dark:text-[#B6C2CF]';

                        return (
                            <div
                                key={node.status_id}
                                style={{ left: node.pos_x, top: node.pos_y, width: NODE_W }}
                                className="absolute"
                            >
                                {/* Jira-style "All" global transition pill directly above status node */}
                                {globalTrans && (
                                    <div className="absolute -top-11 left-1/2 flex -translate-x-1/2 flex-col items-center">
                                        <button
                                            type="button"
                                            onClick={(e) => {
                                                e.stopPropagation();
                                                onSelectTransition(globalTransIdx);
                                            }}
                                            data-testid={`workflow-global-pill-${node.status.slug}`}
                                            className={`inline-flex cursor-pointer items-center gap-1 rounded-full border px-2 py-0.5 text-[10px] font-semibold shadow-xs transition-colors ${
                                                globalSelected
                                                    ? 'border-[var(--accent-primary)] bg-[var(--accent-primary)] text-white'
                                                    : 'border-[var(--border-default)] bg-[var(--bg-elevated)] text-[var(--text-secondary)] hover:border-[var(--accent-primary)]'
                                            }`}
                                        >
                                            <span>{t('agile.workflows.allBadge')}</span>
                                            {ruleCountFor(globalTrans) > 0 && (
                                                <span className="rounded-full bg-black/10 px-1 text-[9px]">
                                                    {ruleCountFor(globalTrans)}
                                                </span>
                                            )}
                                        </button>
                                        <div
                                            className={`h-3.5 w-0.5 ${
                                                globalSelected ? 'bg-[var(--accent-primary)]' : 'bg-[#626F86]'
                                            }`}
                                        />
                                        <div
                                            className={`h-0 w-0 border-x-4 border-t-[5px] border-x-transparent ${
                                                globalSelected
                                                    ? 'border-t-[var(--accent-primary)]'
                                                    : 'border-t-[#626F86]'
                                            }`}
                                        />
                                    </div>
                                )}

                                {/* Main Status Node Card */}
                                <div
                                    onPointerEnter={() => {
                                        if (connecting && connecting.fromStatusId !== node.status_id) {
                                            setHoveredTargetId(node.status_id);
                                        }
                                    }}
                                    onPointerLeave={() => {
                                        if (hoveredTargetId === node.status_id) setHoveredTargetId(null);
                                    }}
                                    onPointerDown={(e) => {
                                        e.stopPropagation();
                                        onSelectStatus(node.status_id);
                                        if (!canManage) return;
                                        const pt = getCanvasCoords(e.clientX, e.clientY);
                                        draggingRef.current = {
                                            statusId: node.status_id,
                                            offsetX: pt.x - node.pos_x,
                                            offsetY: pt.y - node.pos_y,
                                            moved: false,
                                        };
                                    }}
                                    onClick={(e) => {
                                        e.stopPropagation();
                                        onSelectStatus(node.status_id);
                                    }}
                                    style={{ height: NODE_H }}
                                    className={`group relative flex flex-col justify-between rounded-lg border-2 px-3 py-2 shadow-sm transition-shadow ${
                                        canManage ? 'cursor-move' : 'cursor-pointer'
                                    } ${catStyle} ${
                                        isNodeSelected || isDropTarget
                                            ? 'ring-2 ring-[var(--accent-primary)] ring-offset-2 ring-offset-[var(--bg-surface)]'
                                            : ''
                                    }`}
                                    data-testid={`workflow-node-${node.status.slug}`}
                                >
                                    <div className="flex items-center justify-between gap-1.5">
                                        <span className="truncate text-xs font-bold uppercase tracking-wide">
                                            {node.status.name}
                                        </span>
                                        {canManage && nodes.length > 1 && (
                                            <button
                                                type="button"
                                                onPointerDown={(e) => e.stopPropagation()}
                                                onClick={(e) => {
                                                    e.stopPropagation();
                                                    onRemoveNode(node.status_id);
                                                }}
                                                aria-label={t('common.remove')}
                                                className="cursor-pointer rounded px-1 text-xs leading-none opacity-60 hover:bg-black/10 hover:opacity-100"
                                            >
                                                ×
                                            </button>
                                        )}
                                    </div>
                                    <div className="flex items-center justify-between text-[10px]">
                                        <span className="opacity-80">{node.status.category.replace('_', ' ')}</span>
                                        {node.is_initial && (initialCount === 1 || !canManage) ? (
                                            <Badge
                                                variant="outline"
                                                className="border-current/30 px-1.5 py-0 text-[9px]"
                                            >
                                                {t('ui.initialBadge')}
                                            </Badge>
                                        ) : (
                                            canManage && (
                                                <button
                                                    type="button"
                                                    onPointerDown={(e) => e.stopPropagation()}
                                                    onClick={(e) => {
                                                        e.stopPropagation();
                                                        onSetInitial(node.status_id);
                                                    }}
                                                    className="cursor-pointer underline opacity-80 hover:opacity-100"
                                                >
                                                    {t('agile.workflows.setInitial')}
                                                </button>
                                            )
                                        )}
                                    </div>

                                    {/* Drag-to-connect right-edge handle */}
                                    {canManage && (
                                        <button
                                            type="button"
                                            title={t('agile.workflows.dragToConnect')}
                                            aria-label={t('agile.workflows.dragToConnect')}
                                            onPointerDown={(e) => {
                                                e.stopPropagation();
                                                const start = {
                                                    x: node.pos_x + NODE_W,
                                                    y: node.pos_y + NODE_H / 2,
                                                };
                                                setConnecting({
                                                    fromStatusId: node.status_id,
                                                    start,
                                                    current: start,
                                                });
                                            }}
                                            className="absolute top-1/2 -right-2.5 flex size-5 -translate-y-1/2 cursor-crosshair items-center justify-center rounded-full border border-[var(--accent-primary)] bg-[var(--bg-elevated)] text-[var(--accent-fg)] opacity-0 shadow-xs transition-opacity group-hover:opacity-100"
                                        >
                                            <Plus className="size-3" />
                                        </button>
                                    )}
                                </div>
                            </div>
                        );
                    })}
                </div>
            </div>
        </div>
    );
}
