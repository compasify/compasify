import type { Editor } from '@open-pencil/core';
import type { SceneNode } from '@open-pencil/scene-graph';

/** Selects every layer of the page like the first selected one: a copy of the same component, or its kind and name. */
export function selectSimilar(editor: Editor) {
    const { graph, state } = editor;
    const model = graph.getNode([...state.selectedIds][0] ?? '');
    if (!model) return;
    const found: string[] = [];
    const isLike = (node: SceneNode) =>
        node.type === model.type &&
        (model.type === 'INSTANCE' ? node.componentId === model.componentId : node.name === model.name);
    const look = (id: string) => {
        const node = graph.getNode(id);
        if (!node) return;
        if (isLike(node)) found.push(id);
        node.childIds.forEach(look);
    };
    graph.getNode(state.currentPageId)?.childIds.forEach(look);
    editor.select(found);
}
