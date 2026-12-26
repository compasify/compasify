import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';
import { arrowHead, connectorPath, type Line, type Box, type WhiteboardElement } from '@/lib/whiteboard/elements';
import { strokeWidth } from '@/lib/whiteboard/shapes';
import { dashOf, leaveEditor, PEN_COLORS, PEN_FILLS } from './WhiteboardElementView';

export interface Connector {
    el: WhiteboardElement;
    line: Line;
}

export function WhiteboardConnectors({
    connectors,
    selection,
    link,
}: {
    connectors: Connector[];
    selection: Set<string>;
    /** The connector being drawn. */
    link: { from: Box; to: Box; free: boolean } | null;
}) {
    const drawn = link && connectorPath(link.from, link.to, link.free ? 'straight' : 'curve');
    return (
        <svg className="pointer-events-none absolute top-0 left-0 h-px w-px overflow-visible">
            {connectors.map(({ el, line }) => {
                const chosen = selection.has(el.id);
                const width = strokeWidth(el);
                const heads = el.arrows ?? 'end';
                const color = el.color && !chosen ? el.color : null;
                const fill = chosen
                    ? 'fill-[var(--accent-primary)]'
                    : color
                      ? PEN_FILLS[color]
                      : 'fill-[var(--text-muted)]';
                return (
                    <g key={el.id} data-element={el.id} data-testid="whiteboard-connector">
                        <path
                            d={line.d}
                            fill="none"
                            stroke="transparent"
                            strokeWidth={Math.max(14, width)}
                            className="cursor-pointer"
                            style={{ pointerEvents: 'stroke' }}
                        />
                        <path
                            d={line.d}
                            fill="none"
                            strokeWidth={width}
                            strokeDasharray={dashOf(el)}
                            className={
                                chosen
                                    ? 'stroke-[var(--accent-primary)]'
                                    : color
                                      ? PEN_COLORS[color]
                                      : 'stroke-[var(--text-muted)]'
                            }
                        />
                        {heads !== 'none' && <path d={arrowHead(line.end, line.endAngle, width)} className={fill} />}
                        {heads === 'both' && (
                            <path d={arrowHead(line.start, line.startAngle, width)} className={fill} />
                        )}
                    </g>
                );
            })}
            {drawn && (
                <>
                    <path
                        d={drawn.d}
                        fill="none"
                        strokeWidth={2}
                        strokeDasharray="6 4"
                        className="stroke-[var(--accent-primary)]"
                    />
                    <path d={arrowHead(drawn.end, drawn.endAngle, 2)} className="fill-[var(--accent-primary)]" />
                </>
            )}
        </svg>
    );
}

export function ConnectorLabels({
    connectors,
    editing,
    onText,
    onDone,
}: {
    connectors: Connector[];
    editing: string | null;
    onText: (id: string, text: string, height: number) => void;
    onDone: () => void;
}) {
    const { t } = useTranslation();
    return connectors
        .filter(({ el }) => el.text || editing === el.id)
        .map(({ el, line }) => (
            <div
                key={el.id}
                data-element={el.id}
                style={{ left: line.middle.x, top: line.middle.y }}
                className={cn(
                    'absolute w-max max-w-40 -translate-x-1/2 -translate-y-1/2 rounded bg-[var(--bg-elevated)] px-1.5 py-0.5 text-center text-xs text-[var(--text-secondary)] shadow-2xs',
                )}
            >
                {editing === el.id ? (
                    <input
                        autoFocus
                        value={el.text ?? ''}
                        maxLength={80}
                        aria-label={t('whiteboardHub.connectorLabel')}
                        placeholder={t('whiteboardHub.connectorLabel')}
                        className="w-28 bg-transparent text-center outline-none"
                        onChange={(event) => onText(el.id, event.target.value, 0)}
                        onBlur={onDone}
                        onPointerDown={(event) => event.stopPropagation()}
                        onKeyDown={(event) => {
                            event.stopPropagation();
                            if (event.key === 'Enter' || event.key === 'Escape') {
                                event.preventDefault();
                                leaveEditor(event.currentTarget);
                            }
                        }}
                    />
                ) : (
                    el.text
                )}
            </div>
        ));
}
