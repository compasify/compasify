import '@open-pencil/core/runtime-assets/install';
import { createDefaultEditorState, createEditor, type Editor, type EditorState } from '@open-pencil/core';
import { exportFigFile, readFigFile } from '@open-pencil/core/io/formats/fig';
import type { IconProvider } from '@open-pencil/core/icons';
import { fontManager } from '@open-pencil/core/text';
import { SceneGraph } from '@open-pencil/scene-graph';
import { createShaderRasterizer } from '@open-pencil/vue/canvas/surface';
import { EDITOR_KEY } from '@open-pencil/vue';
import { LIBRARY_ASSET_SOURCE_KEY } from '@open-pencil/vue/controls/library-assets';
import { createApp, effectScope, shallowReactive } from 'vue';
import { apiRequest } from '@/lib/http';
import './devWorkers';
import { DesignLibraries } from './libraries';
import { PrototypeEditing, readFileFields } from './prototype';

/**
 * One open interface design. The engine reports its state through Vue's reactivity, so its logic runs
 * in a Vue context that draws nothing; every control on screen is ours (see `engine.tsx`).
 */
export interface InterfaceSession {
    id: string;
    editor: Editor;
    /** How its screens lead to one another. */
    prototype: PrototypeEditing;
    /** The published designs it takes components, styles and variables from. */
    libraries: DesignLibraries;
    /** The editor's own state, with the settings of the view that only we keep. */
    state: EditorState & { showRulers: boolean };
    /** The middle of what the canvas shows, where new things are placed. */
    middle: () => { x: number; y: number };
    /** Told by the canvas as it changes size. */
    resized: (width: number, height: number) => void;
    /** Runs engine logic that needs the editor, until `stop` is called. */
    setup: <T>(logic: () => T) => { value: T; stop: () => void };
    /** The design as a `.fig` file. */
    write: (name: string) => Promise<Uint8Array<ArrayBuffer>>;
    /** Every word of the design, for search. */
    text: () => string;
    dispose: () => void;
}

export interface FontFamily {
    family: string;
    files: { weight: number; italic: boolean; url: string }[];
}

const WEIGHTS: Record<number, string> = {
    100: 'Thin',
    200: 'ExtraLight',
    300: 'Light',
    400: 'Regular',
    500: 'Medium',
    600: 'SemiBold',
    700: 'Bold',
    800: 'ExtraBold',
    900: 'Black',
};

function styleName(weight: number, italic: boolean): string {
    const name = WEIGHTS[weight] ?? 'Regular';
    if (!italic) return name;
    return name === 'Regular' ? 'Italic' : `${name} Italic`;
}

/** The engine's own source of icons is a service elsewhere; this one has none. */
const NO_ICONS: IconProvider = {
    search: async () => ({ icons: [], total: 0, collections: {} }),
    icons: async () => new Map(),
    previews: async () => new Map(),
    collections: async () => [],
    browse: async () => [],
};

let opened = 0;
let fonts: Promise<void> | null = null;

/** Offers the fonts this server holds. Nothing is asked of font services elsewhere. */
function prepareFonts(given?: FontFamily[]): Promise<void> {
    fonts ??= (async () => {
        fontManager.setOnlineFontProviders({ google: false, fontsource: false });
        const { data } = given
            ? { data: { fonts: given } }
            : await apiRequest<{ fonts: FontFamily[] }>('/design/brand');
        const families = data?.fonts ?? [];
        const files = new Map(
            families.flatMap(({ family, files }) =>
                files.map(
                    (file) => [`${family}\n${styleName(file.weight, file.italic)}`.toLowerCase(), file.url] as const,
                ),
            ),
        );
        fontManager.setHostFontLoader(async (family, style) => {
            const key = `${family}\n${style.replace(/\b(semi|extra|demi) bold/i, '$1Bold').replace(/extra light/i, 'ExtraLight')}`;
            const url = files.get(key.toLowerCase());
            if (!url) return null;
            const answer = await fetch(url);
            return answer.ok ? answer.arrayBuffer() : null;
        });
        fontManager.setHostFontCatalog(
            families.map(({ family, files }) => ({
                family,
                faces: files.map(({ weight, italic }) => ({ weight, italic, style: styleName(weight, italic) })),
            })),
        );
        // Missing once is not missing for good.
        if (!data) fonts = null;
    })();
    return fonts;
}

export async function openSession(
    file: File | null,
    options: {
        editable: boolean;
        userName: string;
        /** The fonts to use where the person is not signed in; ours otherwise. */
        fonts?: FontFamily[];
    },
): Promise<InterfaceSession> {
    await prepareFonts(options.fonts);
    const graph = file ? await readFigFile(file, { populate: 'none' }) : new SceneGraph();
    const fileFields = file ? await readFileFields(file) : new Map();
    const state = shallowReactive({
        ...createDefaultEditorState(graph.getPages()[0]?.id ?? graph.rootId),
        showRulers: true,
    });
    const editor = createEditor({
        graph,
        state,
        shaderRasterizer: createShaderRasterizer(),
        skipInitialGraphSetup: file !== null,
        getUserName: () => options.userName,
        icons: NO_ICONS,
    });
    if (file) editor.subscribeToGraph();
    // Library components and styles live on a hidden page, which others must receive with the copies made of them.
    for (const { id, internalOnly } of graph.getPages(true)) if (internalOnly) await editor.loadPageNodes(id);
    editor.setReadOnly(!options.editable);

    const app = createApp({ render: () => null });
    app.provide(EDITOR_KEY, editor);
    const libraries = new DesignLibraries(editor);
    app.provide(LIBRARY_ASSET_SOURCE_KEY, libraries.source);
    const size = { width: 0, height: 0 };
    const stops = new Set<() => void>();
    return {
        id: `session-${++opened}`,
        editor,
        prototype: new PrototypeEditing(editor, fileFields),
        libraries,
        state,
        middle: () => ({
            x: (size.width / 2 - state.panX) / state.zoom,
            y: (size.height / 2 - state.panY) / state.zoom,
        }),
        resized: (width, height) => {
            Object.assign(size, { width, height });
            editor.setViewportSize(width, height);
        },
        setup: (logic) => {
            const scope = effectScope(true);
            const value = app.runWithContext(() => scope.run(logic)!);
            const stop = () => {
                stops.delete(stop);
                scope.stop();
            };
            stops.add(stop);
            return { value, stop };
        },
        write: async (name) => {
            const { renderer } = editor;
            const bytes = await exportFigFile(editor.graph, {
                documentName: name,
                // Draws the picture that lists show.
                ck: renderer?.ck,
                renderer: renderer ?? undefined,
                pageId: state.currentPageId,
            });
            return new Uint8Array(bytes);
        },
        text: () =>
            [...editor.graph.nodes.values()]
                .flatMap((node) => (node.type === 'TEXT' && node.text.trim() ? [node.text.trim()] : []))
                .join('\n'),
        dispose: () => {
            [...stops].forEach((stop) => stop());
            editor.releaseGraphResources(editor.graph);
        },
    };
}
