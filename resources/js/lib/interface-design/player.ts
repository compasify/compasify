import { computeAllLayouts } from '@open-pencil/core/layout';
import type { SceneNode } from '@open-pencil/scene-graph';
import { getNodeLocalMatrix } from '@open-pencil/scene-graph/coordinate';
import Matrix from '@open-pencil/scene-graph/matrix';
import type { AnimatedLayer } from '@open-pencil/scene-graph/motion';
import { easingPosition, easingSeconds } from '@open-pencil/scene-graph/variables';
import { Painter } from './painter';
import type { Interaction, Motion, Prototype, Side, Transition, Trigger } from './prototype';
import { inBetween, looksOf, type Looks } from './smartAnimate';

interface Point {
    x: number;
    y: number;
}
type Matrix3 = ReturnType<typeof Matrix.identity>;
type Undo = () => void;

const DRAG_FROM = 8;
const TOWARDS: Record<Side, Point> = {
    LEFT: { x: -1, y: 0 },
    RIGHT: { x: 1, y: 0 },
    TOP: { x: 0, y: -1 },
    BOTTOM: { x: 0, y: 1 },
};
const STILL: Transition = { motion: 'INSTANT', side: 'RIGHT', duration: 0, easing: { easing: 'LINEAR' } };

/** How far along each of two screens is, in screens, `at` (0 to 1) of the way through a transition. */
export function placesAt(motion: Motion, side: Side, at: number) {
    const way = TOWARDS[side];
    const place = (amount: number, opacity = 1) => ({ x: way.x * amount + 0, y: way.y * amount + 0, opacity });
    switch (motion) {
        case 'MOVE':
            return { from: place(0), to: place(1 - at), isFromAbove: false };
        case 'PUSH':
            return { from: place(-at), to: place(1 - at), isFromAbove: false };
        case 'SLIDE':
            return { from: place(-0.3 * at), to: place(1 - at), isFromAbove: false };
        case 'MOVE_OUT':
            return { from: place(at), to: place(0), isFromAbove: true };
        case 'SLIDE_OUT':
            return { from: place(at), to: place(-0.3 * (1 - at)), isFromAbove: true };
        default:
            return { from: place(0), to: place(0, Math.min(1, Math.max(0, at))), isFromAbove: false };
    }
}

/** One frame on the stage: the screen itself, or an overlay above it. */
interface View {
    id: string;
    canvas: HTMLCanvasElement;
    /** How much of the frame shows, in units of the design. */
    width: number;
    height: number;
    /** How far each frame inside, and the screen itself, is scrolled. */
    scroll: Map<string, Point>;
    /** Where it lies on the stage. */
    at: Point;
    /** What lies between an overlay and the screen. */
    backdrop: HTMLElement | null;
    closesOutside: boolean;
    transition: Transition;
}

interface Hit {
    node: SceneNode;
    /** From the corner of the view to the corner of the layer. */
    corner: Point;
}

export interface PlayerEvents {
    onScreen: (id: string) => void;
}

/** Plays a prototype inside an element. It changes the design it is given, so it needs one of its own. */
export class Player {
    private readonly graph;
    private readonly stage = document.createElement('div');
    private readonly stops: (() => void)[] = [];
    private readonly timers = new Map<string, number>();
    private readonly originals = new Map<string, string>();
    private screen!: View;
    private overlays: View[] = [];
    private history: { id: string; scroll: Map<string, Point>; transition: Transition }[] = [];
    private scale = 1;
    private running: { finish: () => void } | null = null;
    private hovered = new Map<string, Undo | null>();
    private pressed: { at: Point; last: Point; hasMoved: boolean; isDone: boolean; undo: Undo | null } | null = null;
    private redrawing = 0;
    private isGone = false;

    private constructor(
        private readonly host: HTMLElement,
        private readonly prototype: Prototype,
        private readonly pageId: string,
        private readonly painter: Painter,
        private readonly events: PlayerEvents,
    ) {
        this.graph = prototype.graph;
    }

    static async open(
        host: HTMLElement,
        prototype: Prototype,
        pageId: string,
        startId: string,
        events: PlayerEvents,
    ): Promise<Player> {
        let player: Player | null = null;
        const painter = await Painter.open(() => player?.redraw());
        try {
            const screens = prototype.screens(pageId).map(({ id }) => id);
            await painter.prepare(prototype.graph, pageId, screens);
            player = new Player(host, prototype, pageId, painter, events);
            player.listen();
            player.start(startId);
            return player;
        } catch (reason) {
            painter.dispose();
            throw reason;
        }
    }

    /** Begins at a screen, with everything as it was drawn. */
    start(id: string) {
        this.settle();
        for (const [instance, component] of this.originals) this.swap(instance, component);
        this.originals.clear();
        this.history = [];
        this.overlays.forEach((view) => this.drop(view));
        this.overlays = [];
        const before = this.screen as View | undefined;
        this.screen = this.viewOf(id);
        before?.canvas.remove();
        this.stage.append(this.screen.canvas);
        this.arrange();
        this.arrived();
    }

    get canGoBack() {
        return this.history.length > 0;
    }

    back() {
        this.settle();
        const last = this.history.pop();
        if (!last) return;
        this.show(last.id, last.transition, { scroll: last.scroll, isBack: true });
    }

    dispose() {
        this.isGone = true;
        this.settle();
        this.stopTimers();
        cancelAnimationFrame(this.redrawing);
        this.stops.forEach((stop) => stop());
        this.stage.remove();
        this.painter.dispose();
    }

    /* Drawing */

    private viewOf(id: string): View {
        const canvas = document.createElement('canvas');
        canvas.style.cssText = 'position:absolute;left:0;top:0;transform-origin:0 0';
        return {
            id,
            canvas,
            width: 0,
            height: 0,
            scroll: new Map(),
            at: { x: 0, y: 0 },
            backdrop: null,
            closesOutside: false,
            transition: STILL,
        };
    }

    /** Fits the stage into the element and draws everything on it. */
    private arrange() {
        const frame = this.graph.getNode(this.screen.id);
        if (!frame) return;
        const page = this.graph.getNode(this.pageId);
        const device = page && this.prototype.field(page, 'prototypeDevice')?.size;
        const room = { width: this.host.clientWidth, height: this.host.clientHeight };
        if (room.width === 0 || room.height === 0) return;
        const width = device?.x || frame.width;
        this.scale = Math.min(1, room.width / width, device?.y ? room.height / device.y : Infinity);
        const height = device?.y || Math.min(frame.height, room.height / this.scale);
        Object.assign(this.screen, { width, height });
        Object.assign(this.stage.style, {
            width: `${width * this.scale}px`,
            height: `${height * this.scale}px`,
        });
        for (const view of this.overlays) this.place(view);
        for (const view of [this.screen, ...this.overlays]) {
            this.clampScroll(view);
            this.draw(view);
        }
    }

    private place(view: View, openedBy?: Hit, offset?: Point | null) {
        const frame = this.graph.getNode(view.id);
        if (!frame) return;
        view.width = Math.min(frame.width, this.screen.width);
        view.height = Math.min(frame.height, this.screen.height);
        const position = this.prototype.field(frame, 'overlayPositionType') ?? 'CENTER';
        if (position === 'MANUAL') {
            if (openedBy)
                view.at = { x: openedBy.corner.x + (offset?.x ?? 0), y: openedBy.corner.y + (offset?.y ?? 0) };
            return;
        }
        const [spareX, spareY] = [this.screen.width - view.width, this.screen.height - view.height];
        const isTop = position.startsWith('TOP');
        const isBottom = position.startsWith('BOTTOM');
        view.at = {
            x: position.endsWith('LEFT') ? 0 : position.endsWith('RIGHT') ? spareX : spareX / 2,
            y: isTop ? 0 : isBottom ? spareY : spareY / 2,
        };
    }

    private draw(view: View, motion?: ReadonlyMap<string, AnimatedLayer>) {
        if (view.width === 0) return;
        const scroll = view.scroll.get(view.id) ?? { x: 0, y: 0 };
        const { width, height } = view;
        this.painter.draw(view.canvas, this.graph, view.id, {
            scale: this.scale * Math.min(2, window.devicePixelRatio || 1),
            ...scroll,
            width,
            height,
            moved: this.movedLayers(view),
            motion,
        });
        Object.assign(view.canvas.style, {
            left: `${view.at.x * this.scale}px`,
            top: `${view.at.y * this.scale}px`,
            width: `${width * this.scale}px`,
            height: `${height * this.scale}px`,
        });
    }

    private redraw() {
        if (this.isGone) return;
        cancelAnimationFrame(this.redrawing);
        this.redrawing = requestAnimationFrame(() => {
            // A transition draws every frame of its own.
            if (!this.running) [this.screen, ...this.overlays].forEach((view) => this.draw(view));
        });
    }

    /** Where scrolling takes the layers of a view. */
    private movedLayers(view: View) {
        const moved = new Map<string, Point & { opacity: number }>();
        for (const [id, scroll] of view.scroll) {
            const isWhole = id === view.id;
            for (const child of this.graph.getChildren(id)) {
                const shift = this.shiftOf(child, scroll, isWhole);
                if (shift.x !== 0 || shift.y !== 0) moved.set(child.id, { ...shift, opacity: 1 });
            }
        }
        return moved;
    }

    /** The screen itself moves as a whole, so what stays put moves the other way. */
    private shiftOf(child: SceneNode, scroll: Point, isWhole: boolean): Point {
        const behavior = this.prototype.field(child, 'scrollBehavior') ?? 'SCROLLS';
        const stays = behavior === 'FIXED_WHEN_CHILD_OF_SCROLLING_FRAME';
        const stuck = behavior === 'STICKY_SCROLLS' ? Math.max(0, scroll.y - child.y) : 0;
        if (isWhole) return stays ? { ...scroll } : { x: 0, y: stuck };
        return stays ? { x: 0, y: 0 } : { x: -scroll.x, y: stuck - scroll.y };
    }

    /* Scrolling */

    private roomToScroll(view: View, node: SceneNode): Point {
        const direction = this.prototype.field(node, 'scrollDirection') ?? 'NONE';
        const isWhole = node.id === view.id;
        const shown = isWhole ? view : node;
        let [right, bottom] = isWhole ? [node.width, node.height] : [0, 0];
        for (const child of this.graph.getChildren(node.id)) {
            if (!child.visible) continue;
            if (direction === 'HORIZONTAL' || direction === 'BOTH')
                right = Math.max(right, child.x + child.width + node.paddingRight);
            if (direction === 'VERTICAL' || direction === 'BOTH')
                bottom = Math.max(bottom, child.y + child.height + node.paddingBottom);
        }
        return { x: Math.max(0, right - shown.width), y: Math.max(0, bottom - shown.height) };
    }

    private scrollTo(view: View, node: SceneNode, to: Point): boolean {
        const room = this.roomToScroll(view, node);
        const next = { x: Math.min(room.x, Math.max(0, to.x)), y: Math.min(room.y, Math.max(0, to.y)) };
        const now = view.scroll.get(node.id) ?? { x: 0, y: 0 };
        if (next.x === now.x && next.y === now.y) return false;
        view.scroll.set(node.id, next);
        return true;
    }

    private clampScroll(view: View) {
        for (const [id, at] of view.scroll) {
            const node = this.graph.getNode(id);
            if (node) this.scrollTo(view, node, at);
            else view.scroll.delete(id);
        }
    }

    /** Scrolls the innermost frame under a point that still has room that way. */
    private scrollBy(point: Point, by: Point): boolean {
        const view = this.viewAt(point) ?? this.screen;
        const under = this.layersAt(view, point, () => true).map(({ node }) => node);
        const whole = this.graph.getNode(view.id);
        const frames = whole && !under.includes(whole) ? [whole, ...under] : under;
        const moved = frames.toReversed().some((node) => {
            const now = view.scroll.get(node.id) ?? { x: 0, y: 0 };
            return this.scrollTo(view, node, { x: now.x + by.x, y: now.y + by.y });
        });
        if (moved) this.redraw();
        return moved;
    }

    /* Finding layers */

    /** The layers of a view under a point of the stage, from the bottom up. */
    private layersAt(view: View, point: Point, wants: (node: SceneNode) => boolean): Hit[] {
        const hits: Hit[] = [];
        this.walk(view, (node, toView) => {
            const inverse = Matrix.invert(toView);
            if (!inverse) return false;
            const { x, y } = Matrix.mapPoint(inverse, { x: point.x - view.at.x, y: point.y - view.at.y });
            const isInside = x >= 0 && y >= 0 && x <= node.width && y <= node.height;
            if (isInside && wants(node)) hits.push({ node, corner: this.cornerOf(view, toView) });
            return isInside || !node.clipsContent;
        });
        return hits;
    }

    private cornerOf(view: View, toView: Matrix3): Point {
        const corner = Matrix.mapPoint(toView, { x: 0, y: 0 });
        return { x: corner.x + view.at.x, y: corner.y + view.at.y };
    }

    /** Visits the visible layers of a view; what `visit` returns says whether to go inside. */
    private walk(view: View, visit: (node: SceneNode, toView: Matrix3) => boolean) {
        const go = (node: SceneNode, toView: Matrix3) => {
            if (!node.visible || !visit(node, toView)) return;
            const scroll = view.scroll.get(node.id) ?? { x: 0, y: 0 };
            for (const child of this.graph.getChildren(node.id)) {
                const shift = this.shiftOf(child, scroll, node.id === view.id);
                const place = getNodeLocalMatrix(child, { x: child.x + shift.x, y: child.y + shift.y });
                go(child, Matrix.multiply(toView, place));
            }
        };
        const whole = this.graph.getNode(view.id);
        const scroll = view.scroll.get(view.id) ?? { x: 0, y: 0 };
        if (whole) go(whole, Matrix.translated(-scroll.x, -scroll.y));
    }

    private viewAt(point: Point): View | null {
        const covers = ({ at, width, height }: View) =>
            point.x >= at.x && point.y >= at.y && point.x <= at.x + width && point.y <= at.y + height;
        return [this.screen, ...this.overlays].findLast(covers) ?? null;
    }

    private with(node: SceneNode, trigger: Trigger): Interaction | undefined {
        return this.prototype.interactions(node).find((interaction) => interaction.trigger === trigger);
    }

    /** Runs what the topmost layer under a point does on a trigger. */
    private fire(point: Point, trigger: Trigger): { undo: Undo | null } | null {
        const view = this.viewAt(point);
        const hit = view && this.layersAt(view, point, (node) => this.with(node, trigger) !== undefined).at(-1);
        const interaction = hit && this.with(hit.node, trigger);
        return interaction ? { undo: this.run(interaction, hit) } : null;
    }

    /* What interactions do */

    /** Returns how to take it back, for what lasts only while something is hovered or pressed. */
    private run(interaction: Interaction, hit: Hit): Undo | null {
        const { action, transition } = interaction;
        if (action === null) return null;
        this.settle();
        if (action === 'BACK') {
            this.back();
            return null;
        }
        if (action === 'CLOSE') {
            const closed = this.overlays.at(-1);
            if (closed) this.close(closed);
            return null;
        }
        if (action === 'URL') {
            // Only web addresses: a design may come from anyone.
            if (/^https?:\/\//i.test(interaction.url)) window.open(interaction.url, '_blank', 'noopener,noreferrer');
            return null;
        }
        const target = interaction.targetId ? this.graph.getNode(interaction.targetId) : undefined;
        if (!target) return null;
        if (action === 'SWAP_STATE') return this.changeVariant(hit.node, target, transition);
        if (action === 'SCROLL_TO') {
            this.glideTo(target, transition);
            return null;
        }
        const screen = this.prototype.screenOf(target);
        if (!screen) return null;
        if (action === 'OVERLAY') return this.open(screen, transition, hit, interaction.offset);
        if (action === 'SWAP' && this.overlays.length > 0) {
            const before = this.overlays.at(-1);
            if (before) this.close(before, STILL);
            return this.open(screen, transition, hit, interaction.offset);
        }
        if (screen.id === this.screen.id && this.overlays.length === 0) return null;
        // Swapping a screen leaves no step to go back to.
        if (action === 'NAVIGATE')
            this.history.push({ id: this.screen.id, scroll: new Map(this.screen.scroll), transition });
        const scroll = interaction.keepsScroll ? this.screen.scroll.get(this.screen.id) : undefined;
        this.show(screen.id, transition, { scroll: scroll && new Map([[screen.id, scroll]]) });
        return () => this.back();
    }

    private show(
        id: string,
        transition: Transition,
        { scroll, isBack = false }: { scroll?: Map<string, Point>; isBack?: boolean },
    ) {
        const from = this.screen;
        const to = this.viewOf(id);
        if (scroll) to.scroll = scroll;
        const looks = transition.motion === 'SMART_ANIMATE' ? looksOf(this.graph, from.id) : null;
        this.overlays.forEach((view) => this.drop(view));
        this.overlays = [];
        this.screen = to;
        this.stage.append(to.canvas);
        this.arrange();
        this.animate(
            transition,
            (at) => {
                if (looks) this.draw(to, inBetween(looks, looksOf(this.graph, id), at));
                else this.between(transition, from, to, at, isBack);
            },
            () => {
                from.canvas.remove();
                this.reset(to);
            },
        );
        this.arrived();
    }

    private between({ motion, side }: Transition, from: View, to: View, at: number, isBack: boolean) {
        const places = placesAt(motion, side, isBack ? 1 - at : at);
        const [first, second] = isBack ? [to, from] : [from, to];
        this.shift(first, places.from);
        this.shift(second, places.to);
        first.canvas.style.zIndex = places.isFromAbove ? '1' : '0';
        second.canvas.style.zIndex = places.isFromAbove ? '0' : '1';
    }

    private shift({ canvas }: View, { x, y, opacity }: Point & { opacity: number }) {
        const { width, height } = this.screen;
        canvas.style.transform = `translate(${x * width * this.scale}px, ${y * height * this.scale}px)`;
        canvas.style.opacity = `${opacity}`;
    }

    private reset({ canvas }: View) {
        canvas.style.transform = '';
        canvas.style.opacity = '';
        canvas.style.zIndex = '';
    }

    private open(frame: SceneNode, transition: Transition, hit: Hit, offset: Point | null): Undo | null {
        if (this.overlays.some(({ id }) => id === frame.id)) return null;
        const view = this.viewOf(frame.id);
        view.transition = transition;
        view.closesOutside = this.prototype.field(frame, 'overlayBackgroundInteraction') === 'CLOSE_ON_CLICK_OUTSIDE';
        const look = this.prototype.field(frame, 'overlayBackgroundAppearance');
        view.backdrop = document.createElement('div');
        view.backdrop.style.cssText = 'position:absolute;inset:0;pointer-events:none';
        if (look?.backgroundType === 'SOLID_COLOR' && look.backgroundColor) {
            const { r, g, b, a } = look.backgroundColor;
            view.backdrop.style.background = `rgba(${r * 255}, ${g * 255}, ${b * 255}, ${a})`;
        }
        this.place(view, hit, offset);
        this.overlays.push(view);
        this.stage.append(view.backdrop, view.canvas);
        this.draw(view);
        this.animateOverlay(view, transition, false, () => this.reset(view));
        this.arrived();
        return () => this.close(view);
    }

    private close(view: View, transition = view.transition) {
        if (!this.overlays.includes(view)) return;
        this.settle();
        this.overlays = this.overlays.filter((other) => other !== view);
        this.animateOverlay(view, transition, true, () => this.drop(view));
        this.arrived();
    }

    private animateOverlay(view: View, transition: Transition, isBack: boolean, done: () => void) {
        // An overlay has no screen before it to push away or to grow out of.
        const { motion } = transition;
        const kind = motion === 'SMART_ANIMATE' ? 'DISSOLVE' : motion;
        this.animate(
            transition,
            (at) => {
                const shown = isBack ? 1 - at : at;
                const places = placesAt(kind.endsWith('_OUT') ? 'MOVE' : kind, transition.side, shown);
                this.shift(view, places.to);
                if (view.backdrop) view.backdrop.style.opacity = `${Math.min(1, Math.max(0, shown))}`;
            },
            done,
        );
    }

    private drop(view: View) {
        view.canvas.remove();
        view.backdrop?.remove();
    }

    private swap(instanceId: string, componentId: string) {
        this.graph.swapInstanceComponent(instanceId, componentId, { keepName: true });
        // A file remembers how it was laid out before; now it has to be done again.
        for (let id: string | null = instanceId; id;) {
            const node = this.graph.getNode(id);
            if (!node) break;
            if (node.derivedLayout) this.graph.updateNode(node.id, { derivedLayout: null });
            id = node.parentId;
        }
        computeAllLayouts(this.graph, this.pageId);
        this.painter.forget();
    }

    private changeVariant(node: SceneNode, target: SceneNode, transition: Transition): Undo | null {
        const instance = [node, ...this.prototype.ancestors(node)].find(
            (layer) =>
                layer.type === 'INSTANCE' && this.prototype.variantsFor(layer).some(({ id }) => id === target.id),
        );
        const before = instance?.componentId;
        if (!instance || !before || before === target.id) return null;
        if (!this.originals.has(instance.id)) this.originals.set(instance.id, before);
        const change = (componentId: string) => {
            this.settle();
            const views = [this.screen, ...this.overlays];
            const view = views.find(({ id }) => id === instance.id || this.graph.isDescendant(instance.id, id));
            if (!view || !this.graph.getNode(instance.id)) return;
            const looks: Looks | null = transition.motion === 'INSTANT' ? null : looksOf(this.graph, view.id);
            this.swap(instance.id, componentId);
            this.draw(view);
            if (looks)
                this.animate(
                    transition,
                    (at) => this.draw(view, inBetween(looks, looksOf(this.graph, view.id), at)),
                    () => this.draw(view),
                );
            this.arrived();
        };
        change(target.id);
        return () => change(before);
    }

    private glideTo(target: SceneNode, transition: Transition) {
        const view = [this.screen, ...this.overlays].find(({ id }) => this.graph.isDescendant(target.id, id));
        if (!view) return;
        let place = { x: target.x, y: target.y };
        for (const frame of this.prototype.ancestors(target)) {
            const room = this.roomToScroll(view, frame);
            if (room.x > 0 || room.y > 0) {
                const from = view.scroll.get(frame.id) ?? { x: 0, y: 0 };
                const goal = { x: Math.min(room.x, place.x), y: Math.min(room.y, place.y) };
                const step = (at: number) => {
                    this.scrollTo(view, frame, {
                        x: from.x + (goal.x - from.x) * at,
                        y: from.y + (goal.y - from.y) * at,
                    });
                    this.draw(view);
                };
                this.animate(transition, step, () => step(1));
                return;
            }
            if (frame.id === view.id) return;
            place = { x: place.x + frame.x, y: place.y + frame.y };
        }
    }

    /* Time */

    private animate(transition: Transition, step: (at: number) => void, done: () => void) {
        const seconds = transition.motion === 'INSTANT' ? 0 : easingSeconds(transition.easing, transition.duration);
        if (seconds <= 0 || window.matchMedia('(prefers-reduced-motion: reduce)').matches) {
            done();
            return;
        }
        let frame = 0;
        const began = performance.now();
        const running = {
            finish: () => {
                cancelAnimationFrame(frame);
                if (this.running === running) this.running = null;
                step(1);
                done();
            },
        };
        const tick = () => {
            const elapsed = (performance.now() - began) / 1000;
            if (elapsed >= seconds) {
                running.finish();
                return;
            }
            step(easingPosition(transition.easing, elapsed, transition.duration));
            frame = requestAnimationFrame(tick);
        };
        this.running = running;
        step(0);
        frame = requestAnimationFrame(tick);
    }

    /** Ends what is moving at once. */
    private settle() {
        this.running?.finish();
    }

    private stopTimers() {
        this.timers.forEach((timer) => window.clearTimeout(timer));
        this.timers.clear();
    }

    /** Starts the clocks of what shows now and stops those of what is gone. */
    private arrived() {
        const waiting = new Map<string, { hit: Hit; interaction: Interaction }>();
        for (const view of [this.screen, ...this.overlays])
            this.walk(view, (node, toView) => {
                const interaction = this.with(node, 'AFTER_TIMEOUT');
                if (interaction)
                    waiting.set(`${node.id} ${node.componentId ?? ''}`, {
                        hit: { node, corner: this.cornerOf(view, toView) },
                        interaction,
                    });
                return true;
            });
        for (const [key, timer] of this.timers)
            if (!waiting.has(key)) {
                window.clearTimeout(timer);
                this.timers.delete(key);
            }
        for (const [key, { hit, interaction }] of waiting) {
            if (this.timers.has(key)) continue;
            this.timers.set(
                key,
                window.setTimeout(() => {
                    this.timers.delete(key);
                    if (!this.isGone) this.run(interaction, hit);
                }, interaction.delay * 1000),
            );
        }
        this.events.onScreen(this.screen.id);
    }

    /* Input */

    private pointOf(event: MouseEvent): Point {
        const box = this.stage.getBoundingClientRect();
        return { x: (event.clientX - box.left) / this.scale, y: (event.clientY - box.top) / this.scale };
    }

    private hover(point: Point | null) {
        const reacts: Trigger[] = ['ON_HOVER', 'MOUSE_ENTER', 'MOUSE_LEAVE'];
        const find = () => {
            const view = point && this.viewAt(point);
            return view ? this.layersAt(view, point, (node) => reacts.some((trigger) => this.with(node, trigger))) : [];
        };
        const hits = find();
        for (const [id, undo] of this.hovered) {
            if (hits.some(({ node }) => node.id === id)) continue;
            this.hovered.delete(id);
            undo?.();
            const node = this.graph.getNode(id);
            const leaving = node && this.with(node, 'MOUSE_LEAVE');
            if (node && leaving) this.run(leaving, { node, corner: { x: 0, y: 0 } });
        }
        for (const hit of hits) {
            if (this.hovered.has(hit.node.id)) continue;
            this.hovered.set(hit.node.id, null);
            const hovering = this.with(hit.node, 'ON_HOVER');
            const entering = this.with(hit.node, 'MOUSE_ENTER');
            if (entering) this.run(entering, hit);
            if (hovering) this.hovered.set(hit.node.id, this.run(hovering, hit));
        }
        const clickable = point && this.viewAt(point);
        const acts: Trigger[] = ['ON_CLICK', 'ON_PRESS', 'DRAG', 'MOUSE_DOWN', 'MOUSE_UP'];
        const isLink =
            clickable && this.layersAt(clickable, point, (node) => acts.some((trigger) => this.with(node, trigger)));
        this.stage.style.cursor = isLink?.length ? 'pointer' : '';
    }

    private release(event: PointerEvent) {
        const press = this.pressed;
        this.pressed = null;
        if (!press) return;
        const point = this.pointOf(event);
        press.undo?.();
        this.fire(point, 'MOUSE_UP');
        if (press.isDone || press.hasMoved) return;
        const top = this.overlays.at(-1);
        if (top?.closesOutside && this.viewAt(point) !== top) {
            this.close(top);
            return;
        }
        if (!this.fire(point, 'ON_CLICK')) this.hint();
    }

    /** Shows what can be clicked, after a click on nothing. */
    hint() {
        const view = this.overlays.at(-1) ?? this.screen;
        this.walk(view, (node, toView) => {
            if (!this.with(node, 'ON_CLICK')) return true;
            const mark = document.createElement('div');
            const corner = this.cornerOf(view, toView);
            Object.assign(mark.style, {
                position: 'absolute',
                pointerEvents: 'none',
                zIndex: '2',
                left: `${corner.x * this.scale}px`,
                top: `${corner.y * this.scale}px`,
                width: `${node.width * this.scale}px`,
                height: `${node.height * this.scale}px`,
                background: 'color-mix(in srgb, var(--accent-primary) 25%, transparent)',
                outline: '2px solid var(--accent-primary)',
            });
            this.stage.append(mark);
            const fading = mark.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 600 });
            fading.onfinish = () => mark.remove();
            return true;
        });
    }

    private listen() {
        const { stage, host } = this;
        stage.dataset.testid = 'prototype-stage';
        stage.style.cssText = 'position:relative;overflow:hidden;flex:none;touch-action:none;user-select:none';
        host.append(stage);
        const on = <Name extends keyof HTMLElementEventMap>(
            name: Name,
            react: (event: HTMLElementEventMap[Name]) => void,
        ) => {
            stage.addEventListener(name, react, { passive: false });
        };
        on('pointerdown', (event) => {
            if (event.button !== 0) return;
            stage.setPointerCapture(event.pointerId);
            const point = this.pointOf(event);
            this.pressed = { at: point, last: point, hasMoved: false, isDone: false, undo: null };
            this.fire(point, 'MOUSE_DOWN');
            this.pressed.undo = this.fire(point, 'ON_PRESS')?.undo ?? null;
        });
        on('pointermove', (event) => {
            const point = this.pointOf(event);
            const press = this.pressed;
            if (!press) {
                this.hover(point);
                return;
            }
            if (!press.hasMoved && Math.hypot(point.x - press.at.x, point.y - press.at.y) * this.scale > DRAG_FROM) {
                press.hasMoved = true;
                press.isDone = this.fire(press.at, 'DRAG') !== null;
            }
            // A finger scrolls what it drags.
            if (press.hasMoved && !press.isDone && event.pointerType !== 'mouse')
                this.scrollBy(press.at, { x: press.last.x - point.x, y: press.last.y - point.y });
            press.last = point;
        });
        on('pointerup', (event) => this.release(event));
        on('pointercancel', () => {
            this.pressed?.undo?.();
            this.pressed = null;
        });
        on('pointerleave', () => {
            if (!this.pressed) this.hover(null);
        });
        on('wheel', (event) => {
            const isSideways = event.shiftKey && event.deltaX === 0;
            const by = isSideways ? { x: event.deltaY, y: 0 } : { x: event.deltaX, y: event.deltaY };
            const point = this.pointOf(event);
            if (this.scrollBy(point, { x: by.x / this.scale, y: by.y / this.scale })) event.preventDefault();
        });
        const pressKey = (event: KeyboardEvent) => {
            if (event.ctrlKey || event.metaKey || event.altKey) return;
            for (const view of [this.screen, ...this.overlays].toReversed()) {
                let found: { hit: Hit; interaction: Interaction } | undefined;
                this.walk(view, (node, toView) => {
                    const interaction = this.prototype
                        .interactions(node)
                        .find(({ trigger, keyCode }) => trigger === 'ON_KEY_DOWN' && keyCode === event.keyCode);
                    if (interaction) found = { interaction, hit: { node, corner: this.cornerOf(view, toView) } };
                    return true;
                });
                if (!found) continue;
                event.preventDefault();
                this.run(found.interaction, found.hit);
                return;
            }
        };
        window.addEventListener('keydown', pressKey);
        const watching = new ResizeObserver(() => {
            this.settle();
            this.arrange();
        });
        watching.observe(host);
        this.stops.push(
            () => window.removeEventListener('keydown', pressKey),
            () => watching.disconnect(),
        );
    }
}
