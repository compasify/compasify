import { MousePointer2 } from 'lucide-react';
import { useTranslation } from '@/i18n';
import type { DesignRoom, Guest } from '@/lib/interface-design/room';
import { observed, useSession } from './engine';

/** Where the others point and what they have selected. */
export const GuestCursors = observed(function GuestCursors({ room }: { room: DesignRoom }) {
    const { editor, state } = useSession();
    void state.sceneVersion;
    const { zoom, panX, panY, currentPageId } = state;
    const here = room.guests.value.filter(({ cursor }) => cursor?.page === currentPageId);
    return (
        <div className="pointer-events-none absolute inset-0 overflow-hidden" data-testid="interface-guests">
            {here.map(({ client, name, color, cursor, selection }) => (
                <div key={client}>
                    {selection.map((id) => {
                        const node = editor.graph.getNode(id);
                        if (!node) return null;
                        const at = editor.graph.getAbsolutePosition(id);
                        return (
                            <span
                                key={id}
                                className="absolute border-2"
                                style={{
                                    borderColor: color,
                                    left: at.x * zoom + panX,
                                    top: at.y * zoom + panY,
                                    width: node.width * zoom,
                                    height: node.height * zoom,
                                }}
                            />
                        );
                    })}
                    {cursor && (
                        <span
                            className="absolute transition-[left,top] duration-100 motion-reduce:transition-none"
                            style={{ left: cursor.x * zoom + panX, top: cursor.y * zoom + panY }}
                        >
                            <MousePointer2 className="h-4 w-4" style={{ color, fill: color }} />
                            <span
                                className="ml-3 block max-w-40 truncate rounded px-1.5 py-0.5 text-[11px] font-medium text-white"
                                style={{ backgroundColor: color }}
                            >
                                {name}
                            </span>
                        </span>
                    )}
                </div>
            ))}
        </div>
    );
});

/** Who else has the design open. A click shows what they look at. */
export const GuestList = observed(function GuestList({ room }: { room: DesignRoom }) {
    const { t } = useTranslation();
    const { editor, state, middle } = useSession();
    const guests = room.guests.value;
    if (guests.length === 0) return null;
    const visit = async ({ cursor }: Guest) => {
        if (!cursor || !editor.graph.getNode(cursor.page)) return;
        if (cursor.page !== state.currentPageId) await editor.switchPage(cursor.page);
        const at = middle();
        state.panX += (at.x - cursor.x) * state.zoom;
        state.panY += (at.y - cursor.y) * state.zoom;
        editor.requestRender();
    };
    return (
        <span className="flex items-center -space-x-1.5 px-1" data-testid="interface-guest-list">
            {guests.slice(0, 5).map((guest) => (
                <button
                    key={guest.client}
                    type="button"
                    title={guest.name}
                    aria-label={t('interface.guests.visit', { name: guest.name })}
                    className="grid size-6 place-items-center rounded-full border-2 border-[var(--bg-elevated)] text-[10px] font-semibold text-white"
                    style={{ backgroundColor: guest.color }}
                    onClick={() => void visit(guest)}
                >
                    {(guest.name.trim()[0] ?? '?').toLocaleUpperCase()}
                </button>
            ))}
            {guests.length > 5 && (
                <span className="pl-2.5 text-xs text-[var(--text-secondary)]">+{guests.length - 5}</span>
            )}
        </span>
    );
});
