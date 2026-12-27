import { layerAt, pinText, placeOf, readPin } from '../pins';
import type { Fill } from '@open-pencil/scene-graph';
import { expect, test, vi } from 'vitest';
import { cropOf, transformOf } from '../crop';
import { DesignLibraries, libraryIdOf, publishedRevision } from '../libraries';
import { type InterfaceSession, openSession } from '../session';
import { selectSimilar } from '../similar';
import { createStyle, deleteStyle, isLibraryStyle, updateStyle } from '../styles';
import { readPublishedLibraryRevision } from '@open-pencil/core/library';

vi.mock('@open-pencil/core/runtime-assets/install', () => ({}));

const paint = (r: number): Fill => ({ type: 'SOLID', color: { r, g: 0, b: 0, a: 1 }, opacity: 1, visible: true });

const open = async (): Promise<InterfaceSession> => openSession(null, { editable: true, userName: 'An' });

function box({ editor }: InterfaceSession, r: number, type: 'RECTANGLE' | 'COMPONENT' = 'RECTANGLE') {
    return editor.graph.createNode(type, editor.state.currentPageId, {
        name: 'Box',
        width: 80,
        height: 40,
        fills: [paint(r)],
    }).id;
}
const red = ({ editor }: InterfaceSession, id: string) => editor.graph.getNode(id)?.fills[0]?.color.r;
const styleOf = ({ editor }: InterfaceSession, id: string) => editor.graph.getNode(id)?.fillStyleId ?? '';

test('a style is made from a layer, changes what uses it, and can be undone', async () => {
    const session = await open();
    const { editor } = session;
    const [first, second] = [box(session, 0.2), box(session, 0.9)];
    createStyle(editor, 'fill', first, 'Brand');
    const style = styleOf(session, first);
    expect(style).not.toBe('');
    expect(isLibraryStyle(editor, style)).toBe(false);

    await updateStyle(editor, 'fill', style, second);
    expect(red(session, first)).toBeCloseTo(0.9);
    editor.undoAction();
    expect(red(session, first)).toBeCloseTo(0.2);

    await deleteStyle(editor, style);
    expect(red(session, first)).toBeCloseTo(0.2);
    expect(styleOf(session, first)).toBe('');
    session.dispose();
});

test('a published design gives its components to another, which updates when asked', async () => {
    const [source, target] = [await open(), await open()];
    const part = box(source, 0.2, 'COMPONENT');
    createStyle(source.editor, 'fill', part, 'Brand');
    expect(source.libraries.publishable()).toMatchObject({ components: 1, styles: 1 });
    expect(await source.libraries.publish(7, 'Kit')).toBe(true);
    expect(await source.libraries.publish(7, 'Kit')).toBe(false);
    expect(publishedRevision(source.editor, 7)).not.toBeNull();
    expect(publishedRevision(source.editor, 8)).toBeNull();

    const libraries = new DesignLibraries(target.editor, () => readPublishedLibraryRevision(source.editor.graph));
    const id = libraryIdOf(7);
    expect(await libraries.enable(id)).toBe(true);
    const revision = libraries.list()[0]!;
    expect(libraries.source.styles('fill').map(({ name }) => name)).toEqual(['Brand']);
    const asset = libraries.components(revision)[0]!;
    const placed = libraries.place(revision, asset.key, { x: 100, y: 100 })!;
    expect(red(target, placed)).toBeCloseTo(0.2);

    source.editor.updateNodeWithUndo(part, { fills: [paint(0.7)], fillStyleId: null }, 'Recolor');
    expect(await source.libraries.publish(7, 'Kit')).toBe(true);
    await libraries.load(true);
    expect(libraries.isOutdated(id)).toBe(true);
    expect(red(target, placed)).toBeCloseTo(0.2);
    await libraries.update(id);
    expect(libraries.isOutdated(id)).toBe(false);
    expect(red(target, placed)).toBeCloseTo(0.7);

    libraries.disable(id);
    expect(libraries.list()).toEqual([]);
    source.dispose();
    target.dispose();
});

test('layers like the selected one are selected together', async () => {
    const session = await open();
    const ids = [box(session, 0.1), box(session, 0.2)];
    box(session, 0.3, 'COMPONENT');
    session.editor.select([ids[0]!]);
    selectSimilar(session.editor);
    expect([...session.editor.state.selectedIds]).toEqual(ids);
    session.dispose();
});

test('a crop reads back as it was set', () => {
    const [layer, image] = [
        { width: 100, height: 100 },
        { width: 400, height: 200 },
    ];
    const crop = { zoom: 2, x: 0.25, y: 0.75 };
    const read = cropOf(transformOf(crop, layer, image), layer, image);
    expect(read.zoom).toBeCloseTo(2);
    expect(read.x).toBeCloseTo(0.25);
    expect(read.y).toBeCloseTo(0.75);
});

test('a comment stays with its layer, even a locked one', async () => {
    const session = await openSession(null, { editable: true, userName: '', fonts: [] });
    const { graph, state } = session.editor;
    const page = state.currentPageId;
    const back = graph.createNode('FRAME', page, { name: 'Background', width: 200, height: 200, locked: true });
    const layer = layerAt(graph, page, { x: 50, y: 60 });
    expect(layer?.name).toBe('Background');
    expect(layerAt(graph, page, { x: 900, y: 60 })).toBeNull();
    const pin = readPin(pinText(graph, page, { x: 50, y: 60 }, layer))!;
    graph.updateNode(back.id, { x: 100 });
    expect(placeOf(graph, pin)).toMatchObject({ x: 150, y: 60 });
    graph.deleteNode(back.id);
    expect(placeOf(graph, pin)).toMatchObject({ x: 50, y: 60 });
});

test('a library stays the same assets after its design was saved, opened and edited together', async () => {
    const reopen = async (from: InterfaceSession) => {
        const file = new File([await from.write('Kit')], 'kit.fig');
        const next = await openSession(file, { editable: true, userName: '', fonts: [] });
        await next.editor.switchPage(next.editor.graph.getPages()[0]!.id);
        return next;
    };
    const drawn = await openSession(null, { editable: true, userName: '', fonts: [] });
    const { graph } = drawn.editor;
    graph.createNode('COMPONENT', drawn.editor.state.currentPageId, { name: 'Button', width: 80, height: 40 });
    const kit = await reopen(drawn);
    const button = [...kit.editor.graph.getAllNodes()].find(({ type }) => type === 'COMPONENT')!;
    kit.editor.graph.updateNode(button.id, { source: { ...button.source, id: button.id } });
    await kit.libraries.publish(7, 'Kit');

    const target = await openSession(null, { editable: true, userName: '', fonts: [] });
    let shelf = await reopen(kit);
    const libraries = new DesignLibraries(target.editor, () => readPublishedLibraryRevision(shelf.editor.graph));
    const id = libraryIdOf(7);
    await libraries.enable(id);
    const revision = libraries.list()[0]!;
    const placed = libraries.place(revision, libraries.components(revision)[0]!.key, { x: 0, y: 0 })!;

    // Editing together forgets which record of the file a layer came from.
    kit.editor.graph.updateNode(button.id, { source: { ...button.source, id: null }, opacity: 0.5 });
    await kit.libraries.publish(7, 'Kit');
    shelf = await reopen(kit);
    await libraries.load(true);
    await libraries.update(id);
    expect(target.editor.graph.getNode(placed)?.opacity).toBe(0.5);
});

test('a comment finds its layer again in the saved file', async () => {
    const session = await openSession(null, { editable: true, userName: '', fonts: [] });
    session.editor.createShape('RECTANGLE', 0, 0, 100, 100, undefined, 'First');
    const file = async (from: InterfaceSession) => new File([await from.write('D')], 'd.fig');
    const next = await openSession(await file(session), { editable: true, userName: '', fonts: [] });
    await next.editor.switchPage(next.editor.graph.getPages()[0]!.id);
    const { graph, state } = next.editor;
    const box = next.editor.createShape('RECTANGLE', 300, 0, 100, 100, undefined, 'Second');
    const at = { x: 350, y: 50 };
    const pin = readPin(pinText(graph, state.currentPageId, at, layerAt(graph, state.currentPageId, at)))!;
    graph.updateNode(box, { x: 500 });
    const last = await openSession(await file(next), { editable: true, userName: '', fonts: [] });
    await last.editor.switchPage(last.editor.graph.getPages()[0]!.id);
    expect(placeOf(last.editor.graph, pin)).toMatchObject({ x: 550, y: 50 });
});
