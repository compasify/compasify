import type { Editor } from '@open-pencil/core';
import { FigmaAPI } from '@open-pencil/core/figma-api';
import type { SceneNode, SharedStyleKind } from '@open-pencil/scene-graph';
import { createDefaultSourceMetadata } from '@open-pencil/scene-graph/node-defaults';
import {
    internalCanvas,
    newSharedStyleId,
    SHARED_STYLE_FIELDS,
    sharedStyleLayers,
    sharedStylePatch,
    sharedStyleTypeForKind,
} from '@open-pencil/scene-graph/shared-styles';
import { STROKE_LINE_KEYS } from '@open-pencil/scene-graph/strokes';
import { loadEveryPage } from './pages';

/** What a style takes from a layer. A style for strokes keeps their paints, not how thick they are. */
function valuesOf(node: SceneNode, kind: SharedStyleKind): Partial<SceneNode> {
    if (kind === 'stroke') {
        const lines: readonly string[] = STROKE_LINE_KEYS;
        const fills = node.strokes.map((stroke) =>
            Object.fromEntries(Object.entries(stroke).filter(([key]) => !lines.includes(key))),
        );
        return { fills: structuredClone(fills) as unknown as SceneNode['fills'] };
    }
    const fields: readonly (keyof SceneNode)[] = SHARED_STYLE_FIELDS[kind];
    return structuredClone(Object.fromEntries(fields.map((field) => [field, node[field]])));
}

/** The variables those values follow, by the field of the style that follows them. */
function bindingsOf(node: SceneNode, kind: SharedStyleKind): [string, string][] {
    const fields: readonly string[] = SHARED_STYLE_FIELDS[kind];
    return Object.entries(node.boundVariables).flatMap(([path, variable]) => {
        const [field = '', ...rest] = path.split('/');
        if (!fields.includes(field) || typeof variable !== 'string') return [];
        return [[[kind === 'stroke' ? 'fills' : field, ...rest].join('/'), variable] as [string, string]];
    });
}

/** Brings everything that uses the style up to its values, as assigning one of them does. */
function reachUsers(editor: Editor, styleId: string) {
    const style = new FigmaAPI(editor.graph).getStyleById(styleId) as
        | ReturnType<FigmaAPI['createPaintStyle']>
        | ReturnType<FigmaAPI['createEffectStyle']>
        | ReturnType<FigmaAPI['createGridStyle']>
        | ReturnType<FigmaAPI['createTextStyle']>
        | null;
    if (style?.type === 'PAINT') style.paints = [...style.paints];
    else if (style?.type === 'EFFECT') style.effects = [...style.effects];
    else if (style?.type === 'GRID') style.layoutGrids = [...style.layoutGrids];
    else if (style?.type === 'TEXT') {
        const { paragraphIndent } = style;
        style.paragraphIndent = paragraphIndent;
    }
}

/** Makes a style of what `node` looks like, which the layer then follows. */
export function createStyle(editor: Editor, kind: SharedStyleKind, nodeId: string, name: string) {
    const { graph } = editor;
    editor.recordEdit({ label: 'Create style', selection: 'keep' }, () => {
        const node = graph.getNode(nodeId);
        if (!node) return;
        const type = sharedStyleTypeForKind(kind);
        const id = newSharedStyleId();
        const style = graph.createNode(type === 'TEXT' ? 'TEXT' : 'RECTANGLE', internalCanvas(graph).id, {
            fills: [],
            effects: [],
            layoutGrids: [],
            ...valuesOf(node, kind),
            name,
            sharedStyleType: type,
            internalOnly: true,
            source: { ...createDefaultSourceMetadata(), id },
        });
        for (const [path, variable] of bindingsOf(node, kind)) graph.bindVariable(style.id, path, variable);
        graph.updateNode(node.id, sharedStylePatch(graph, kind, node, id, graph.getNode(style.id) ?? style));
        reachUsers(editor, id);
    });
    editor.requestRender();
}

/** Gives a style the look of `node`; everything that uses the style changes with it. */
export async function updateStyle(editor: Editor, kind: SharedStyleKind, styleId: string, nodeId: string) {
    await loadEveryPage(editor);
    const { graph } = editor;
    editor.recordEdit({ label: 'Update style', selection: 'keep' }, () => {
        const node = graph.getNode(nodeId);
        const style = sharedStyleLayers(graph).get(styleId);
        if (!node || !style) return;
        const bindings = bindingsOf(node, kind);
        for (const path of Object.keys(style.boundVariables)) graph.unbindVariable(style.id, path);
        graph.updateNode(style.id, valuesOf(node, kind));
        for (const [path, variable] of bindings) graph.bindVariable(style.id, path, variable);
        graph.updateNode(node.id, sharedStylePatch(graph, kind, node, styleId, graph.getNode(style.id) ?? style));
        reachUsers(editor, styleId);
    });
    editor.requestRender();
}

export function renameStyle(editor: Editor, styleId: string, name: string) {
    const style = sharedStyleLayers(editor.graph).get(styleId);
    if (style) editor.updateNodeWithUndo(style.id, { name }, 'Rename style');
}

/** Deletes a style. What used it keeps its look. */
export async function deleteStyle(editor: Editor, styleId: string) {
    await loadEveryPage(editor);
    editor.recordEdit({ label: 'Delete style', selection: 'keep' }, () =>
        new FigmaAPI(editor.graph).getStyleById(styleId)?.remove(),
    );
    editor.requestRender();
}

/** Whether the style came from a library, which is then where it is changed. */
export function isLibraryStyle(editor: Editor, styleId: string): boolean {
    return sharedStyleLayers(editor.graph).get(styleId)?.librarySource?.readOnly ?? false;
}
