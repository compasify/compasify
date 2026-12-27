import type { ClipboardPayload, Editor } from '@open-pencil/core';
import { isSVGMarkup } from '@open-pencil/core/io/formats/svg';
import { extractImageFilesFromClipboard } from '@open-pencil/vue/canvas/drop';
import { hasDocumentTextSelection, isEditing } from '@open-pencil/vue/editor/keyboard';
import type { InterfaceSession } from './session';

/** What was copied last, for a paste in the same tab: the layers themselves rather than their text form. */
let copied: ClipboardPayload | null = null;

const isLayers = (html: string) => /(<|&lt;)!--\(figma\)/.test(html);

export async function copyLayers(editor: Editor): Promise<boolean> {
    if (editor.state.selectedIds.size === 0) return false;
    const payload = await editor.prepareCopy();
    if (!payload.html) return false;
    copied = payload;
    const item = new ClipboardItem({
        'text/html': new Blob([payload.html], { type: 'text/html' }),
        'text/plain': new Blob([payload.plainText], { type: 'text/plain' }),
    });
    // Without access to the clipboard, copying still works within this tab.
    await navigator.clipboard.write([item]).catch(() => undefined);
    return true;
}

export async function cutLayers(editor: Editor): Promise<void> {
    if (await copyLayers(editor)) editor.deleteSelected();
}

function target({ editor, middle }: InterfaceSession) {
    const { cursorCanvasX, cursorCanvasY } = editor.state;
    return cursorCanvasX != null && cursorCanvasY != null ? { x: cursorCanvasX, y: cursorCanvasY } : middle();
}

async function paste(session: InterfaceSession, html: string, text: string): Promise<void> {
    const { editor } = session;
    const isOwn = copied?.snapshot && (!html || isLayers(html)) && (!text || text === copied.plainText);
    if (isOwn && copied?.snapshot) return editor.pasteSnapshot(copied.snapshot);
    if (isLayers(html)) {
        await editor.pasteFromHTML(html);
        return;
    }
    const { x, y } = target(session);
    if (isSVGMarkup(text)) await editor.pasteSVG(text, x, y);
    else if (text) await editor.pasteText(text, x, y);
}

/** Paste from a menu, where no paste event brings the content. */
export async function pasteLayers(session: InterfaceSession): Promise<void> {
    const item = await navigator.clipboard
        .read()
        .then((items) => items[0])
        .catch(() => undefined);
    const read = async (type: string) =>
        item?.types.includes(type) ? await item.getType(type).then((blob) => blob.text()) : '';
    await paste(session, await read('text/html'), await read('text/plain'));
}

/** Ctrl+C, Ctrl+X and Ctrl+V on the canvas; fields and selected text keep the browser's own. */
export function bindClipboard(session: InterfaceSession, editable: boolean): () => void {
    const { editor } = session;
    const onCopy = (event: ClipboardEvent) => {
        if (isEditing(event) || hasDocumentTextSelection() || editor.state.selectedIds.size === 0) return;
        event.preventDefault();
        void copyLayers(editor);
    };
    const onCut = (event: ClipboardEvent) => {
        if (isEditing(event) || hasDocumentTextSelection()) return;
        event.preventDefault();
        void cutLayers(editor);
    };
    const onPaste = (event: ClipboardEvent) => {
        if (isEditing(event)) return;
        event.preventDefault();
        const images = extractImageFilesFromClipboard(event);
        if (images.length > 0) {
            const { x, y } = target(session);
            void editor.placeImageFiles(images, x, y);
            return;
        }
        const { clipboardData } = event;
        void paste(session, clipboardData?.getData('text/html') ?? '', clipboardData?.getData('text/plain') ?? '');
    };
    window.addEventListener('copy', onCopy);
    if (editable) {
        window.addEventListener('cut', onCut);
        window.addEventListener('paste', onPaste);
    }
    return () => {
        window.removeEventListener('copy', onCopy);
        window.removeEventListener('cut', onCut);
        window.removeEventListener('paste', onPaste);
    };
}
