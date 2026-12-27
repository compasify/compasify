import { createEditor, type Editor } from '@open-pencil/core';
import { exportFigFile, readFigFile } from '@open-pencil/core/io/formats/fig';
import { SceneGraph } from '@open-pencil/scene-graph';
import { easingPreset } from '@open-pencil/scene-graph/variables';
import { describe, expect, it } from 'vitest';
import { PrototypeEditing, readFileFields } from '../prototype';

const EMPTY = new Map();
const layer = (editor: Editor, name: string) => {
    const found = [...editor.graph.nodes.values()].find((node) => node.name === name);
    if (!found) throw new Error(`${name} is missing`);
    return found;
};

function twoScreens() {
    const editor = createEditor({ graph: new SceneGraph() });
    editor.createShape('FRAME', 0, 0, 375, 800, undefined, 'Home');
    editor.createShape('FRAME', 500, 0, 375, 1600, undefined, 'Details');
    return editor;
}

async function reopened(editor: Editor) {
    const bytes = await exportFigFile(editor.graph, { documentName: 'Trial' });
    const file = new File([new Uint8Array(bytes)], 'trial.fig');
    const next = createEditor({
        graph: await readFigFile(file, { populate: 'none' }),
        skipInitialGraphSetup: true,
    });
    next.subscribeToGraph();
    await next.switchPage(next.graph.getPages()[0].id);
    return { editor: next, prototype: new PrototypeEditing(next, await readFileFields(file)) };
}

describe('prototype', () => {
    it('keeps links, starts and scrolling in the file', async () => {
        const first = twoScreens();
        const drawn = new PrototypeEditing(first, EMPTY);
        drawn.add(layer(first, 'Home'), layer(first, 'Details').id);
        const [link] = drawn.interactions(layer(first, 'Home'));
        drawn.change(layer(first, 'Home'), link, {
            trigger: 'AFTER_TIMEOUT',
            delay: 2,
            transition: { motion: 'MOVE_OUT', side: 'TOP', duration: 0.5, easing: easingPreset('GENTLE_SPRING') },
        });
        drawn.set(layer(first, 'Home'), { prototypeStartingPoint: { name: 'Main' } });
        drawn.set(layer(first, 'Details'), { scrollDirection: 'VERTICAL', overlayPositionType: 'BOTTOM_CENTER' });

        const { editor, prototype } = await reopened(first);
        const details = layer(editor, 'Details');
        expect(prototype.interactions(layer(editor, 'Home'))).toMatchObject([
            {
                trigger: 'AFTER_TIMEOUT',
                delay: 2,
                action: 'NAVIGATE',
                targetId: details.id,
                transition: { motion: 'MOVE_OUT', side: 'TOP', duration: 0.5, easing: { easing: 'GENTLE_SPRING' } },
            },
        ]);
        expect(prototype.flows(editor.state.currentPageId)).toEqual([{ id: layer(editor, 'Home').id, name: 'Main' }]);
        expect(prototype.field(details, 'overlayPositionType')).toBe('BOTTOM_CENTER');

        prototype.set(details, { scrollDirection: 'NONE' });
        prototype.set(layer(editor, 'Home'), { prototypeStartingPoint: { name: '' } });
        prototype.remove(layer(editor, 'Home'), prototype.interactions(layer(editor, 'Home'))[0]);
        const again = await reopened(editor);
        expect(again.prototype.field(layer(again.editor, 'Details'), 'scrollDirection')).toBe('NONE');
        expect(again.prototype.flows(again.editor.state.currentPageId)).toEqual([]);
        expect(again.prototype.interactions(layer(again.editor, 'Home'))).toEqual([]);
    });

    it('undoes a link in one step', () => {
        const editor = twoScreens();
        const prototype = new PrototypeEditing(editor, EMPTY);
        prototype.add(layer(editor, 'Home'), layer(editor, 'Details').id);
        editor.undoAction();
        expect(prototype.interactions(layer(editor, 'Home'))).toEqual([]);
        expect(layer(editor, 'Details').source.id).toBeNull();
    });

    it('leaves what it cannot play as it was', () => {
        const editor = twoScreens();
        const prototype = new PrototypeEditing(editor, EMPTY);
        const home = layer(editor, 'Home');
        const actions = [{ connectionType: 'SET_VARIABLE', targetVariableValue: { boolValue: true } }];
        const fields = { prototypeInteractions: [{ event: { interactionType: 'ON_CLICK' }, actions }] };
        prototype.set(home, fields as never);
        const [found] = prototype.interactions(layer(editor, 'Home'));
        expect(found.action).toBeNull();
        prototype.change(layer(editor, 'Home'), found, { trigger: 'ON_HOVER' });
        const [record] = layer(editor, 'Home').source.fig.rawNodeFields.prototypeInteractions as { actions: unknown }[];
        expect(record.actions).toEqual(actions);
    });
});
