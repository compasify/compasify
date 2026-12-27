import type { DesignDocument, DesignElement, DesignFont, DesignOp, DesignPage, DesignProblem } from '@/types/design';

interface Designer {
    add_font(family: string, weight: number, italic: boolean, data: Uint8Array): void;
    apply(document: string, ops: string, ids: string): string;
    measure(element: string): string;
    element(element: string, prefix: string, assets: string, finished: boolean): string;
    check(document: string): string;
    text_box(element: string): Float64Array;
    table_grid(element: string): string;
}

interface Module {
    default: () => Promise<void>;
    Designer: new () => Designer;
    page_background(page: string, width: number, height: number, prefix: string, assets: string): string;
    difference(before: string, after: string): string;
    shape_names(): string[];
    shape_outline(name: string, width: number, height: number): string;
}

const FALLBACK_FONT = 'Inter';

let loading: Promise<Module> | undefined;

async function load(): Promise<Module> {
    const response = await fetch('/build/wasm/manifest.json', { cache: 'no-store' });
    const { hash } = (await response.json()) as { hash?: unknown };
    if (typeof hash !== 'string' || !/^[a-f0-9]{64}$/.test(hash)) throw new Error('The design engine is missing.');
    // A path alone would be read from where this script came from, which is the Vite server in development.
    const url = new URL(`/build/wasm/${hash}/compasify_design_wasm.js`, window.location.origin).href;
    const module = (await import(/* @vite-ignore */ url)) as Module;
    await module.default();
    return module;
}

/**
 * Lays out and draws designs. It is the same code the server uses for files and previews, so what is
 * on screen is what comes out.
 */
export class DesignEngine {
    /** Goes up when a font arrives and everything has to be drawn again. */
    generation = 0;
    private readonly designer: Designer;
    private readonly families = new Map<string, Promise<void>>();
    private readonly listeners = new Set<() => void>();

    private constructor(
        private readonly module: Module,
        /** The families to choose from; it grows when the organization adds its own. */
        public fonts: DesignFont[],
        readonly assets: string,
    ) {
        this.designer = new module.Designer();
    }

    static async open(fonts: DesignFont[], assets: string): Promise<DesignEngine> {
        loading ??= load();
        try {
            const engine = new DesignEngine(await loading, fonts, assets);
            await engine.needFonts([FALLBACK_FONT]);
            return engine;
        } catch (error) {
            loading = undefined;
            throw error;
        }
    }

    subscribe = (listener: () => void) => {
        this.listeners.add(listener);
        return () => this.listeners.delete(listener);
    };

    /** Loads fonts for the engine and, under the same name, for text fields of the browser. */
    async needFonts(families: Iterable<string>): Promise<void> {
        let fresh = false;
        const waiting = [...new Set(families)].map((family) => {
            const known = this.families.get(family);
            if (known) return known;
            const font = this.fonts.find((item) => item.family === family);
            if (!font) return Promise.resolve();
            fresh = true;
            const started = this.loadFont(font);
            this.families.set(family, started);
            return started;
        });
        await Promise.all(waiting);
        if (!fresh) return;
        this.generation += 1;
        this.listeners.forEach((listener) => listener());
    }

    private async loadFont(font: DesignFont) {
        await Promise.all(
            font.files.map(async (file) => {
                try {
                    const response = await fetch(file.url);
                    if (!response.ok) return;
                    const data = await response.arrayBuffer();
                    this.designer.add_font(font.family, file.weight, file.italic, new Uint8Array(data));
                    const face = new FontFace(cssFont(font.family), data, {
                        weight: String(file.weight),
                        style: file.italic ? 'italic' : 'normal',
                    });
                    document.fonts.add(await face.load());
                } catch {
                    // Texts fall back to the default font until the page is opened again.
                }
            }),
        );
    }

    apply(document: DesignDocument, ops: DesignOp[], ids = `${Math.random().toString(36).slice(2, 9)}_`) {
        const after = this.designer.apply(JSON.stringify(document), JSON.stringify(ops), ids);
        return keepEqualParts(document, JSON.parse(after) as DesignDocument);
    }

    difference(before: DesignDocument, after: DesignDocument): DesignOp[] {
        return JSON.parse(this.module.difference(JSON.stringify(before), JSON.stringify(after)));
    }

    measure(element: DesignElement): DesignElement {
        return JSON.parse(this.designer.measure(JSON.stringify(element)));
    }

    draw(element: DesignElement, prefix: string, finished = false): string {
        return this.designer.element(JSON.stringify(element), prefix, this.assets, finished);
    }

    background(page: DesignPage, width: number, height: number, prefix: string): string {
        const bare = JSON.stringify({ id: page.id, background: page.background, elements: [] });
        return this.module.page_background(bare, width, height, prefix, this.assets);
    }

    check(document: DesignDocument): DesignProblem[] {
        return JSON.parse(this.designer.check(JSON.stringify(document)));
    }

    /** Where text starts inside a shape. */
    textBox(element: DesignElement): { x: number; y: number; height: number } | null {
        const [x, y, height] = this.designer.text_box(JSON.stringify(element));
        return x === undefined ? null : { x, y, height };
    }

    tableGrid(element: DesignElement): [columns: number[], rows: number[]] {
        return JSON.parse(this.designer.table_grid(JSON.stringify(element)));
    }

    get shapes(): string[] {
        return this.module.shape_names();
    }

    outline(shape: string, width: number, height: number): string {
        return this.module.shape_outline(shape, width, height);
    }
}

export function cssFont(family: string): string {
    return `Design ${family}`;
}

export function fontsOf(document: DesignDocument): string[] {
    const found = new Set<string>([FALLBACK_FONT]);
    for (const page of document.pages) {
        for (const element of page.elements) {
            if (element.font) found.add(element.font);
            element.runs?.forEach((run) => run.font && found.add(run.font));
        }
    }
    return [...found];
}

/** Reuses the parts that did not change, so only what changed is drawn again. */
export function keepEqualParts<T>(before: T, after: T): T {
    if (before === after || typeof before !== 'object' || typeof after !== 'object' || !before || !after) return after;
    if (Array.isArray(before) !== Array.isArray(after)) return after;
    if (Array.isArray(before) && Array.isArray(after)) {
        const byId = new Map(before.filter((item) => item?.id).map((item) => [item.id, item]));
        const kept = after.map((item, index) => keepEqualParts(byId.get(item?.id) ?? before[index], item));
        return kept.length === before.length && kept.every((item, index) => item === before[index])
            ? before
            : (kept as T);
    }
    const old = before as Record<string, unknown>;
    const kept: Record<string, unknown> = {};
    let same = Object.keys(old).length === Object.keys(after).length;
    for (const [key, value] of Object.entries(after)) {
        kept[key] = keepEqualParts(old[key], value);
        if (kept[key] !== old[key] || !(key in old)) same = false;
    }
    return same ? before : (kept as T);
}
