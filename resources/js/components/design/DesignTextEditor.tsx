import { useLayoutEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from '@/i18n';
import { cssFont } from '@/lib/design/engine';
import { replaceRange, type RunStyle, runsOf, styleRange, textOf, tidyRuns } from '@/lib/design/runs';
import type { DesignElement, Run } from '@/types/design';
import { useDesignEditor } from './DesignContext';

function cssOf(run: Run, element: DesignElement): Record<string, string> {
    const css: Record<string, string> = {};
    if (run.font) css['font-family'] = `"${cssFont(run.font)}"`;
    if (run.size) css['font-size'] = `${run.size}px`;
    if (run.weight) css['font-weight'] = String(run.weight);
    if (run.italic !== undefined) css['font-style'] = run.italic ? 'italic' : 'normal';
    if (run.color) css.color = run.color;
    const lines = [
        (run.underline ?? element.underline) && 'underline',
        (run.strike ?? element.strike) && 'line-through',
    ].filter(Boolean);
    if (lines.length > 0) css['text-decoration'] = lines.join(' ');
    return css;
}

function write(host: HTMLElement, runs: Run[], element: DesignElement) {
    host.replaceChildren(
        ...runs.map((run) => {
            const span = document.createElement('span');
            const { text, ...style } = run;
            span.dataset.style = JSON.stringify(style);
            for (const [key, value] of Object.entries(cssOf(run, element))) span.style.setProperty(key, value);
            span.textContent = text;
            return span;
        }),
    );
    // A last empty line only shows when something follows the line break.
    if (textOf(runs).endsWith('\n')) {
        const tail = document.createElement('br');
        tail.dataset.tail = '';
        host.append(tail);
    }
}

function read(host: HTMLElement, fallback: Run): Run[] {
    const runs: Run[] = [];
    const walk = (node: Node, style: Omit<Run, 'text'>) => {
        if (node instanceof Text) {
            runs.push({ ...style, text: node.data });
        } else if (node instanceof HTMLBRElement) {
            if (node.dataset.tail === undefined) runs.push({ ...style, text: '\n' });
        } else if (node instanceof HTMLElement) {
            const own = node.dataset.style ? (JSON.parse(node.dataset.style) as Omit<Run, 'text'>) : style;
            node.childNodes.forEach((child) => walk(child, own));
        }
    };
    const { text: _, ...look } = fallback;
    host.childNodes.forEach((child) => walk(child, look));
    return tidyRuns(runs.length > 0 ? runs : [{ ...look, text: '' }]);
}

function offsetIn(host: HTMLElement, node: Node, offset: number): number {
    const range = document.createRange();
    range.selectNodeContents(host);
    range.setEnd(node, offset);
    return range.toString().length;
}

function placeCursor(host: HTMLElement, start: number, end: number) {
    const point = (offset: number): [Node, number] => {
        const walker = document.createTreeWalker(host, NodeFilter.SHOW_TEXT);
        let left = offset;
        let last: Node | null = null;
        while (walker.nextNode()) {
            last = walker.currentNode;
            const { length } = last as Text;
            if (left <= length) return [last, left];
            left -= length;
        }
        return last ? [last, (last as Text).length] : [host, 0];
    };
    window.getSelection()?.setBaseAndExtent(...point(start), ...point(end));
}

/** Text typed in place, on top of where the engine draws it. */
export function DesignTextEditor({ element, zoom }: { element: DesignElement; zoom: number }) {
    const { t } = useTranslation();
    const { engine, store, text, setText } = useDesignEditor();
    const host = useRef<HTMLDivElement>(null);
    const [runs, setRuns] = useState(() => runsOf(element));
    const runsRef = useRef(runs);
    const elementRef = useRef(element);
    elementRef.current = element;
    const undone = useRef<Run[][]>([]);

    const change = (next: Run[]) => {
        undone.current.push(runsRef.current);
        runsRef.current = next;
        setRuns(next);
    };

    const rewrite = (next: Run[], start: number, end: number) => {
        change(next);
        if (!host.current) return;
        write(host.current, next, elementRef.current);
        placeCursor(host.current, start, end);
    };

    const range = (): [number, number] => {
        const selection = window.getSelection();
        const all = textOf(runsRef.current).length;
        if (!host.current || !selection?.rangeCount || !host.current.contains(selection.anchorNode)) {
            return [text?.start ?? all, text?.end ?? all];
        }
        const found = selection.getRangeAt(0);
        return [
            offsetIn(host.current, found.startContainer, found.startOffset),
            offsetIn(host.current, found.endContainer, found.endOffset),
        ];
    };

    useLayoutEffect(() => {
        if (!host.current) return;
        write(host.current, runsRef.current, elementRef.current);
        host.current.focus();
        placeCursor(host.current, 0, textOf(runsRef.current).length);

        // The toolbar changes the selected part of the text while the cursor stays here.
        const style = (event: Event) => {
            const [start, end] = range();
            rewrite(styleRange(runsRef.current, start, end, (event as CustomEvent<RunStyle>).detail), start, end);
        };
        const report = () => {
            if (!host.current?.contains(window.getSelection()?.anchorNode ?? null)) return;
            const [start, end] = range();
            setText({ id: elementRef.current.id, start, end });
        };
        window.addEventListener('design-text-style', style);
        document.addEventListener('selectionchange', report);
        return () => {
            window.removeEventListener('design-text-style', style);
            document.removeEventListener('selectionchange', report);
        };
        // eslint-disable-next-line react-hooks/exhaustive-deps -- the field is filled once, then owned by the browser
    }, []);

    // Saved when the field goes away, whatever closed it.
    const save = useRef(() => {});
    save.current = () => {
        const next = runsRef.current;
        const current = elementRef.current;
        if (JSON.stringify(next) === JSON.stringify(runsOf(current))) return;
        if (current.type === 'text' && textOf(next).trim() === '') {
            store.run([{ op: 'remove', ids: [current.id] }]);
        } else {
            store.run([{ op: 'update', ids: [current.id], set: { runs: next } }]);
        }
    };
    useLayoutEffect(() => () => save.current(), []);

    const isShape = element.type === 'shape';
    const live = useMemo(() => engine.measure({ ...element, runs, text: undefined }), [engine, element, runs]);
    const start = useMemo(
        () =>
            isShape
                ? engine.textBox({ ...live, runs: runs.some((run) => run.text) ? live.runs : [{ text: 'x' }] })
                : null,
        [engine, isShape, live, runs],
    );
    const size = element.size ?? 24;
    const padding = isShape ? (start?.x ?? 0) : 0;

    return (
        <div
            className="pointer-events-none absolute"
            style={{
                left: element.x * zoom,
                top: element.y * zoom,
                width: element.w * zoom,
                height: live.h * zoom,
                transform: `rotate(${element.rotation ?? 0}deg)`,
            }}
        >
            <div
                ref={host}
                role="textbox"
                aria-multiline="true"
                aria-label={t('design.canvas.textField')}
                contentEditable="plaintext-only"
                suppressContentEditableWarning
                spellCheck={false}
                data-testid="design-text-field"
                className="pointer-events-auto absolute cursor-text whitespace-pre-wrap outline-none [overflow-wrap:anywhere]"
                style={{
                    left: padding * zoom,
                    top: (start?.y ?? 0) * zoom,
                    width: element.w - padding * 2,
                    transform: `scale(${zoom})`,
                    transformOrigin: '0 0',
                    fontFamily: `"${cssFont(element.font ?? 'Inter')}"`,
                    fontSize: size,
                    fontWeight: element.weight ?? 400,
                    fontStyle: element.italic ? 'italic' : 'normal',
                    lineHeight: element.line_height ?? 1.35,
                    letterSpacing: `${element.letter_spacing ?? 0}em`,
                    textTransform: element.uppercase ? 'uppercase' : 'none',
                    textAlign: element.align ?? (isShape ? 'center' : 'left'),
                    color:
                        element.color ??
                        (isShape && typeof element.fill === 'string' ? readableOn(element.fill) : '#111827'),
                    caretColor: 'var(--accent-primary)',
                    paddingLeft: element.list ? size * 1.4 : 0,
                }}
                onInput={() => host.current && change(read(host.current, runsRef.current[0]))}
                onBeforeInput={(event) => {
                    const kind = (event.nativeEvent as InputEvent).inputType;
                    if (kind !== 'insertParagraph' && kind !== 'insertLineBreak') return;
                    event.preventDefault();
                    const [from, to] = range();
                    rewrite(replaceRange(runsRef.current, from, to, '\n'), from + 1, from + 1);
                }}
                onPaste={(event) => {
                    event.preventDefault();
                    event.stopPropagation();
                    const pasted = event.clipboardData.getData('text/plain').replace(/\r\n?/g, '\n');
                    const [from, to] = range();
                    rewrite(
                        replaceRange(runsRef.current, from, to, pasted),
                        from + pasted.length,
                        from + pasted.length,
                    );
                }}
                onKeyDown={(event) => {
                    event.stopPropagation();
                    if (event.nativeEvent.isComposing) return;
                    const command = event.ctrlKey || event.metaKey;
                    if (event.key === 'Escape') {
                        event.preventDefault();
                        setText(null);
                    } else if (event.key === 'Enter' && !command) {
                        // Chrome does not announce a new line in a plain text field.
                        event.preventDefault();
                        const [from, to] = range();
                        rewrite(replaceRange(runsRef.current, from, to, '\n'), from + 1, from + 1);
                    } else if (command && event.key.toLowerCase() === 'z' && !event.shiftKey) {
                        event.preventDefault();
                        const back = undone.current.pop();
                        if (!back || !host.current) return;
                        runsRef.current = back;
                        setRuns(back);
                        write(host.current, back, element);
                        const end = textOf(back).length;
                        placeCursor(host.current, end, end);
                    }
                }}
                onPointerDown={(event) => event.stopPropagation()}
                onDoubleClick={(event) => event.stopPropagation()}
            />
        </div>
    );
}

/** The engine's own choice for text on a colored shape. */
function readableOn(fill: string): string {
    const [r, g, b] = [1, 3, 5].map((at) => {
        const part = Number.parseInt(fill.slice(at, at + 2), 16) / 255;
        return part <= 0.04045 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4;
    });
    return r * 0.2126 + g * 0.7152 + b * 0.0722 > 0.354 ? '#111827' : '#ffffff';
}
