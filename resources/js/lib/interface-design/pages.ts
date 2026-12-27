import type { Editor } from '@open-pencil/core';

/**
 * Reads the layers of pages nobody has opened yet. A change that reaches the whole design, such as
 * one to a shared style, would otherwise miss them.
 */
export async function loadEveryPage(editor: Editor) {
    for (const { id } of editor.graph.getPages(true)) if (editor.isPagePending(id)) await editor.loadPageNodes(id);
}
