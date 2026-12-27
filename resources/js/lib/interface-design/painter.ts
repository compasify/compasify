import { SkiaRenderer } from '@open-pencil/core/canvas';
import { getCanvasKit } from '@open-pencil/core/canvaskit';
import type { SceneGraph } from '@open-pencil/scene-graph';
import type { AnimatedLayer } from '@open-pencil/scene-graph/motion';

type CanvasKit = Awaited<ReturnType<typeof getCanvasKit>>;

/** How a frame is drawn at one moment. */
export interface Moment {
    /** Pixels for each unit of the design. */
    scale: number;
    /** The part of the frame that shows, from its corner. */
    x: number;
    y: number;
    width: number;
    height: number;
    /** Layers drawn somewhere else than they lie, as in a scrolled frame. */
    moved?: ReadonlyMap<string, { x: number; y: number; opacity: number }>;
    /** Layers on their way from one state to another. */
    motion?: ReadonlyMap<string, AnimatedLayer>;
}

/**
 * Draws single frames of a design the way its editor does. Browsers allow few drawing contexts, so
 * there is one of them, and each picture is copied to the canvas that shows it.
 */
export class Painter {
    private readonly canvas = document.createElement('canvas');
    private readonly renderer: SkiaRenderer;
    private readonly context;
    private readonly handle: number;

    private constructor(private readonly ck: CanvasKit) {
        this.canvas.width = 64;
        this.canvas.height = 64;
        this.handle = ck.GetWebGLContext(this.canvas);
        this.context = this.handle ? ck.MakeWebGLContext(this.handle) : null;
        const surface = this.surface();
        if (!surface) throw new Error('This browser cannot draw the design.');
        this.renderer = new SkiaRenderer(ck, surface, this.canvas.getContext('webgl2'));
    }

    private surface() {
        const { width, height } = this.canvas;
        return this.context && this.ck.MakeOnScreenGLSurface(this.context, width, height, this.ck.ColorSpace.SRGB);
    }

    static async open(onChange: () => void): Promise<Painter> {
        const painter = new Painter(await getCanvasKit());
        painter.renderer.images.onPreviewReady = onChange;
        await painter.renderer.loadFonts(onChange);
        return painter;
    }

    /** Loads the fonts of these frames and lays their text out with them. */
    prepare(graph: SceneGraph, pageId: string, frameIds: string[]): Promise<void> {
        return this.renderer.prepareForExport(graph, pageId, frameIds);
    }

    /** To be called after layers changed. */
    forget() {
        this.renderer.invalidateAllPictures();
    }

    draw(target: HTMLCanvasElement, graph: SceneGraph, frameId: string, moment: Moment) {
        const frame = graph.getNode(frameId);
        if (!frame) return;
        const width = Math.max(1, Math.round(moment.width * moment.scale));
        const height = Math.max(1, Math.round(moment.height * moment.scale));
        if (width > this.canvas.width || height > this.canvas.height) {
            this.canvas.width = Math.max(width, this.canvas.width);
            this.canvas.height = Math.max(height, this.canvas.height);
            const surface = this.surface();
            if (!surface) return;
            this.renderer.replaceSurface(surface, { sameContext: true });
        }
        const { ck, renderer } = this;
        renderer.syncFontGeneration();
        graph.clearAbsPosCache();
        const at = graph.getAbsolutePosition(frameId);
        const parent = frame.parentId ? graph.getAbsolutePosition(frame.parentId) : { x: 0, y: 0 };
        const canvas = renderer.surface.getCanvas();
        canvas.clear(ck.TRANSPARENT);
        canvas.save();
        canvas.scale(moment.scale, moment.scale);
        canvas.translate(-moment.x - frame.x, -moment.y - frame.y);
        renderer.images.detailScale = moment.scale;
        const before = renderer.worldViewport;
        renderer.worldViewport = { x: at.x + moment.x, y: at.y + moment.y, w: moment.width, h: moment.height };
        try {
            renderer.renderNode(
                canvas,
                graph,
                frameId,
                { playing: true, layerMotion: moment.moved, motion: moment.motion },
                parent.x,
                parent.y,
            );
        } finally {
            renderer.worldViewport = before;
            canvas.restore();
            renderer.surface.flush();
        }
        if (target.width !== width || target.height !== height) {
            target.width = width;
            target.height = height;
        }
        const copy = target.getContext('2d');
        copy?.clearRect(0, 0, width, height);
        copy?.drawImage(this.canvas, 0, 0, width, height, 0, 0, width, height);
    }

    dispose() {
        this.renderer.destroy();
        this.context?.delete();
        if (this.handle) this.ck.deleteContext(this.handle);
    }
}
