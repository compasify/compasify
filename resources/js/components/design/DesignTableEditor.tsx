import { useMemo } from 'react';
import { useTranslation } from '@/i18n';
import { cssFont } from '@/lib/design/engine';
import type { DesignElement } from '@/types/design';
import { useDesignEditor } from './DesignContext';

/** Fields over the cells of a table. */
export function DesignTableEditor({ element, zoom }: { element: DesignElement; zoom: number }) {
    const { t } = useTranslation();
    const { engine, store, setText } = useDesignEditor();
    const [columns, rows] = useMemo(() => engine.tableGrid(element), [engine, element]);
    const cells = element.rows ?? [];
    const size = element.size ?? 14;

    const save = (row: number, column: number, value: string) => {
        if ((cells[row]?.[column]?.text ?? '') === value) return;
        const next = cells.map((line, at) =>
            at === row ? line.map((cell, index) => (index === column ? { ...cell, text: value } : cell)) : line,
        );
        store.run([{ op: 'update', ids: [element.id], set: { rows: next } }]);
    };

    return (
        <div
            className="absolute"
            style={{
                left: element.x * zoom,
                top: element.y * zoom,
                width: element.w * zoom,
                height: element.h * zoom,
                transform: `rotate(${element.rotation ?? 0}deg)`,
            }}
            onPointerDown={(event) => event.stopPropagation()}
            onDoubleClick={(event) => event.stopPropagation()}
        >
            {cells.map((line, row) =>
                line.map((cell, column) => {
                    const left = columns.slice(0, column).reduce((sum, width) => sum + width, 0);
                    const top = rows.slice(0, row).reduce((sum, height) => sum + height, 0);
                    return (
                        <textarea
                            // eslint-disable-next-line react/no-array-index-key -- cells have no other name
                            key={`${row}-${column}`}
                            autoFocus={row === 0 && column === 0}
                            defaultValue={cell.text}
                            aria-label={t('design.table.cell', { row: row + 1, column: column + 1 })}
                            className="absolute resize-none overflow-hidden border border-transparent bg-transparent text-transparent caret-[var(--accent-primary)] outline-none focus:border-[var(--accent-primary)] focus:bg-[var(--bg-elevated)] focus:text-[var(--text-primary)]"
                            style={{
                                left: left * zoom,
                                top: top * zoom,
                                width: columns[column] * zoom,
                                height: rows[row] * zoom,
                                padding: size * 0.4 * zoom,
                                fontSize: size * zoom,
                                fontFamily: `"${cssFont(element.font ?? 'Inter')}"`,
                                textAlign: cell.align ?? element.align ?? 'left',
                            }}
                            onBlur={(event) => save(row, column, event.target.value)}
                            onKeyDown={(event) => {
                                event.stopPropagation();
                                if (event.key === 'Escape') {
                                    event.currentTarget.blur();
                                    setText(null);
                                }
                            }}
                        />
                    );
                }),
            )}
        </div>
    );
}
