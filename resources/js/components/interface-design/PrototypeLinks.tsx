import type { SceneNode } from '@open-pencil/scene-graph';
import { useState } from 'react';
import { useTranslation } from '@/i18n';
import { observed, useSession } from './engine';

interface Point {
    x: number;
    y: number;
}

function curve(from: Point, to: Point): string {
    const bend = Math.max(40, Math.abs(to.x - from.x) / 2);
    return `M${from.x},${from.y} C${from.x + bend},${from.y} ${to.x - bend},${to.y} ${to.x},${to.y}`;
}

/** Lines from what is clicked to where it leads, and a handle to draw one from the selection. */
export const PrototypeLinks = observed(function PrototypeLinks({ editable }: { editable: boolean }) {
    const { t } = useTranslation();
    const { editor, prototype, state } = useSession();
    const [drawing, setDrawing] = useState<{ to: Point; over: string | null } | null>(null);
    void state.sceneVersion;
    const { graph } = editor;
    const { zoom, panX, panY, currentPageId } = state;
    const boxOf = (node: SceneNode) => {
        const at = graph.getAbsolutePosition(node.id);
        return { x: at.x * zoom + panX, y: at.y * zoom + panY, width: node.width * zoom, height: node.height * zoom };
    };
    const startOf = (node: SceneNode): Point => {
        const { x, y, width, height } = boxOf(node);
        return { x: x + width, y: y + height / 2 };
    };
    const screens = prototype.screens(currentPageId);
    const links: { key: string; path: string; isSelected: boolean }[] = [];
    const visit = (node: SceneNode) => {
        for (const { index, targetId, action } of prototype.interactions(node)) {
            const target = targetId ? graph.getNode(targetId) : undefined;
            if (!target || action === 'SWAP_STATE' || target.id === node.id) continue;
            const box = boxOf(target);
            links.push({
                key: `${node.id} ${index}`,
                path: curve(startOf(node), { x: box.x, y: box.y + Math.min(box.height / 2, 60) }),
                isSelected: state.selectedIds.has(node.id),
            });
        }
        // What lies in an instance follows its component; its links are shown there.
        if (node.type !== 'INSTANCE') graph.getChildren(node.id).forEach(visit);
    };
    screens.forEach(visit);

    const chosen = state.selectedIds.size === 1 ? graph.getNode([...state.selectedIds][0]) : undefined;
    const source = chosen && editable && prototype.canEdit(chosen) && prototype.screenOf(chosen) ? chosen : null;
    const handle = source && startOf(source);

    const follow = (event: React.PointerEvent<SVGCircleElement>) => {
        const box = event.currentTarget.ownerSVGElement?.getBoundingClientRect();
        if (!box || !source) return;
        const to = { x: event.clientX - box.left, y: event.clientY - box.top };
        const own = prototype.screenOf(source)?.id;
        const over = screens.findLast((screen) => {
            const { x, y, width, height } = boxOf(screen);
            return screen.id !== own && to.x >= x && to.y >= y && to.x <= x + width && to.y <= y + height;
        });
        setDrawing({ to, over: over?.id ?? null });
    };
    const target = drawing?.over ? graph.getNode(drawing.over) : undefined;
    const outline = target && boxOf(target);
    return (
        <svg
            className="pointer-events-none absolute inset-0 h-full w-full text-[var(--accent-primary)]"
            data-testid="prototype-links"
        >
            <defs>
                <marker
                    id="prototype-arrow"
                    viewBox="0 0 8 8"
                    refX="7"
                    refY="4"
                    markerWidth="7"
                    markerHeight="7"
                    orient="auto"
                >
                    <path d="M0,0 L8,4 L0,8 z" fill="currentColor" />
                </marker>
            </defs>
            {links.map(({ key, path, isSelected }) => (
                <path
                    key={key}
                    d={path}
                    fill="none"
                    stroke="currentColor"
                    strokeWidth={isSelected ? 2.5 : 1.5}
                    opacity={isSelected ? 1 : 0.55}
                    markerEnd="url(#prototype-arrow)"
                />
            ))}
            {outline && <rect {...outline} fill="none" stroke="currentColor" strokeWidth={2} />}
            {handle && drawing && (
                <path
                    d={curve(handle, drawing.to)}
                    fill="none"
                    stroke="currentColor"
                    strokeWidth={2}
                    markerEnd="url(#prototype-arrow)"
                />
            )}
            {handle && source && (
                <circle
                    cx={handle.x}
                    cy={handle.y}
                    r={7}
                    fill="var(--bg-elevated)"
                    stroke="currentColor"
                    strokeWidth={2}
                    className="pointer-events-auto cursor-crosshair touch-none"
                    data-testid="prototype-handle"
                    onPointerDown={(event) => {
                        event.stopPropagation();
                        event.currentTarget.setPointerCapture(event.pointerId);
                        follow(event);
                    }}
                    onPointerMove={(event) => drawing && follow(event)}
                    onPointerUp={() => {
                        if (drawing?.over) prototype.add(source, drawing.over);
                        setDrawing(null);
                    }}
                    onPointerCancel={() => setDrawing(null)}
                >
                    <title>{t('interface.prototype.drag')}</title>
                </circle>
            )}
        </svg>
    );
});
