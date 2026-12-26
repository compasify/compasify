import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';
import type { WhiteboardElement } from '@/lib/whiteboard/elements';
import { type Cell, tableOf } from '@/lib/whiteboard/table';
import { NOTE_COLORS, TextEditor } from './WhiteboardElementView';

/** The rows and cells of a table. The cell being typed in grows its row. */
export function WhiteboardTable({
    element: el,
    cell,
    letters,
    onText,
    onMove,
    onDone,
}: {
    element: WhiteboardElement;
    cell: Cell | null;
    letters: string;
    onText: (cell: Cell, text: string, height: number) => void;
    /** Goes one cell on or back. */
    onMove: (cell: Cell, step: 1 | -1) => void;
    onDone: () => void;
}) {
    const { t } = useTranslation();
    const { cells, columns, rows } = tableOf(el);
    return (
        <div
            role="table"
            className="grid h-full w-full border-t border-l border-[var(--border-strong)] bg-[var(--bg-elevated)] text-[var(--text-primary)] shadow-sm"
            style={{
                gridTemplateColumns: columns.map((width) => `${width}px`).join(' '),
                gridTemplateRows: rows.map((height) => `${height}px`).join(' '),
            }}
        >
            {cells.flatMap((row, r) =>
                row.map((text, c) => {
                    const head = Boolean(el.head) && r === 0;
                    const editing = cell?.row === r && cell.column === c;
                    return (
                        <div
                            key={`${r}-${c}`}
                            role={head ? 'columnheader' : 'cell'}
                            data-cell={`${r},${c}`}
                            className={cn(
                                'min-w-0 overflow-hidden border-r border-b border-[var(--border-strong)] px-2 py-2',
                                head &&
                                    cn(
                                        'font-semibold',
                                        el.color ? NOTE_COLORS[el.color] : 'bg-[var(--bg-subtle)]',
                                        'border-[var(--border-strong)]',
                                    ),
                                editing && 'outline-2 -outline-offset-2 outline-[var(--accent-primary)]',
                                letters,
                            )}
                        >
                            {editing ? (
                                <TextEditor
                                    value={text}
                                    placeholder={t('whiteboardHub.cellPlaceholder')}
                                    className={letters}
                                    onText={(value, height) => onText({ row: r, column: c }, value, height + 18)}
                                    onTab={(step) => onMove({ row: r, column: c }, step)}
                                    onDone={onDone}
                                />
                            ) : (
                                <p className="break-words whitespace-pre-wrap">{text}</p>
                            )}
                        </div>
                    );
                }),
            )}
        </div>
    );
}
