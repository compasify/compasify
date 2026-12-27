import type { Editor } from '@open-pencil/core';
import { extractExportGraph } from '@open-pencil/core/io';
import { parseFigBuffer } from '@open-pencil/fig';
import type { Easing, SceneGraph, SceneNode } from '@open-pencil/scene-graph';
import { easingPreset } from '@open-pencil/scene-graph/variables';

/**
 * How screens lead to one another. All of it is kept the way `.fig` files keep it, in the fields the
 * engine carries along without reading them, so prototypes of an imported file work here and ours
 * work where the file goes next.
 */

export const TRIGGERS = [
    'ON_CLICK',
    'ON_HOVER',
    'ON_PRESS',
    'DRAG',
    'MOUSE_ENTER',
    'MOUSE_LEAVE',
    'MOUSE_DOWN',
    'MOUSE_UP',
    'ON_KEY_DOWN',
    'AFTER_TIMEOUT',
] as const;
export type Trigger = (typeof TRIGGERS)[number];

export const ACTIONS = ['NAVIGATE', 'OVERLAY', 'SWAP', 'SWAP_STATE', 'SCROLL_TO', 'BACK', 'CLOSE', 'URL'] as const;
export type ActionKind = (typeof ACTIONS)[number];
/** Actions that lead to a layer. */
export const TARGETED: readonly ActionKind[] = ['NAVIGATE', 'OVERLAY', 'SWAP', 'SWAP_STATE', 'SCROLL_TO'];

export const MOTIONS = [
    'INSTANT',
    'DISSOLVE',
    'SMART_ANIMATE',
    'MOVE',
    'MOVE_OUT',
    'PUSH',
    'SLIDE',
    'SLIDE_OUT',
] as const;
export type Motion = (typeof MOTIONS)[number];
/** The side a screen comes from or, when it moves out, goes to. */
export const SIDES = ['LEFT', 'RIGHT', 'TOP', 'BOTTOM'] as const;
export type Side = (typeof SIDES)[number];

export const EASINGS = [
    'LINEAR',
    'IN_CUBIC',
    'OUT_CUBIC',
    'INOUT_CUBIC',
    'IN_BACK_CUBIC',
    'OUT_BACK_CUBIC',
    'INOUT_BACK_CUBIC',
    'GENTLE_SPRING',
    'SPRING_PRESET_ONE',
    'SPRING_PRESET_TWO',
    'SPRING_PRESET_THREE',
] as const satisfies readonly Easing['easing'][];

export interface Transition {
    motion: Motion;
    side: Side;
    /** Seconds. */
    duration: number;
    easing: Easing;
}

export interface Interaction {
    /** Its place among the records of the layer. */
    index: number;
    trigger: Trigger;
    /** Seconds until an `AFTER_TIMEOUT` starts. */
    delay: number;
    /** The key code of `ON_KEY_DOWN`. */
    keyCode: number | null;
    /** Null for what only another editor can do, such as a change of a variable. It is left as it is. */
    action: ActionKind | null;
    targetId: string | null;
    url: string;
    newTab: boolean;
    keepsScroll: boolean;
    /** Where an overlay goes when it is placed by hand, from the corner of the layer that opens it. */
    offset: { x: number; y: number } | null;
    transition: Transition;
}

interface Guid {
    sessionID: number;
    localID: number;
}
interface ActionRecord {
    transitionNodeID?: Guid;
    connectionType?: string;
    navigationType?: string;
    transitionType?: string;
    transitionDuration?: number;
    easingType?: string;
    easingFunction?: number[];
    connectionURL?: string;
    openUrlInNewTab?: boolean;
    transitionPreserveScroll?: boolean;
    overlayRelativePosition?: { x: number; y: number };
}
interface InteractionRecord {
    id?: Guid;
    event?: {
        interactionType?: string;
        transitionTimeout?: number;
        keyTrigger?: { triggerDevice?: string; keyCodes?: number[] };
    };
    actions?: ActionRecord[];
    isDeleted?: boolean;
    stateManagementVersion?: number;
}

interface Color {
    r: number;
    g: number;
    b: number;
    a: number;
}
/** Fields of a layer that matter when it plays and that the engine does not read. */
export interface PrototypeFields {
    scrollDirection?: 'NONE' | 'HORIZONTAL' | 'VERTICAL' | 'BOTH';
    scrollBehavior?: 'SCROLLS' | 'FIXED_WHEN_CHILD_OF_SCROLLING_FRAME' | 'STICKY_SCROLLS';
    overlayPositionType?: (typeof OVERLAY_POSITIONS)[number];
    overlayBackgroundInteraction?: 'NONE' | 'CLOSE_ON_CLICK_OUTSIDE';
    overlayBackgroundAppearance?: { backgroundType?: 'NONE' | 'SOLID_COLOR'; backgroundColor?: Color };
    prototypeStartingPoint?: { name?: string; description?: string; position?: string };
    prototypeDevice?: { type?: string; size?: { x: number; y: number }; presetIdentifier?: string };
    prototypeBackgroundColor?: Color;
}
export const OVERLAY_POSITIONS = [
    'CENTER',
    'TOP_LEFT',
    'TOP_CENTER',
    'TOP_RIGHT',
    'BOTTOM_LEFT',
    'BOTTOM_CENTER',
    'BOTTOM_RIGHT',
    'MANUAL',
] as const;

const FIELDS = [
    'scrollDirection',
    'scrollBehavior',
    'overlayPositionType',
    'overlayBackgroundInteraction',
    'overlayBackgroundAppearance',
    'prototypeStartingPoint',
    'prototypeDevice',
    'prototypeBackgroundColor',
] as const satisfies readonly (keyof PrototypeFields)[];

/** What the file says about each layer, by the identity the layer has in the file. */
export type FileFields = ReadonlyMap<string, PrototypeFields>;

const nameOf = (guid: Guid) => `${guid.sessionID}:${guid.localID}`;
const guidOf = (id: string): Guid | null => {
    const [, sessionID, localID] = /^(\d+):(\d+)$/.exec(id) ?? [];
    return sessionID ? { sessionID: Number(sessionID), localID: Number(localID) } : null;
};

/** Reads the fields the engine passes over. */
export async function readFileFields(file: Blob): Promise<FileFields> {
    const { nodeChanges } = parseFigBuffer(await file.arrayBuffer(), undefined, { NodeChange: ['guid', ...FIELDS] });
    const found = new Map<string, PrototypeFields>();
    for (const change of nodeChanges as unknown as ({ guid?: Guid } & PrototypeFields)[]) {
        const fields = Object.fromEntries(
            FIELDS.flatMap((field) => (change[field] === undefined ? [] : [[field, change[field]]])),
        );
        if (change.guid && Object.keys(fields).length > 0) found.set(nameOf(change.guid), fields);
    }
    return found;
}

/** The layer a copy inside an instance was made from, up to the component. */
function* lineage(graph: SceneGraph, node: SceneNode): Generator<SceneNode> {
    const seen = new Set<string>();
    for (let current: SceneNode | undefined = node; current && !seen.has(current.id);) {
        seen.add(current.id);
        yield current;
        current = current.componentId ? graph.getNode(current.componentId) : undefined;
    }
}

export class Prototype {
    constructor(
        readonly graph: SceneGraph,
        readonly fromFile: FileFields,
    ) {}

    field<Name extends keyof PrototypeFields>(node: SceneNode, name: Name): PrototypeFields[Name] {
        for (const layer of lineage(this.graph, node)) {
            const value =
                (layer.source.fig.rawNodeFields as PrototypeFields)[name] ??
                this.fromFile.get(layer.source.id ?? '')?.[name];
            if (value !== undefined) return value;
        }
        return undefined;
    }

    /** A layer of an instance has the records of its component until it gets its own. */
    protected records(node: SceneNode): readonly InteractionRecord[] {
        for (const layer of lineage(this.graph, node)) {
            const own = layer.source.fig.rawNodeFields.prototypeInteractions;
            if (Array.isArray(own)) return own as InteractionRecord[];
        }
        return [];
    }

    interactions(node: SceneNode): Interaction[] {
        return this.records(node).flatMap((record, index) => this.read(record, index));
    }

    private read(record: InteractionRecord, index: number): Interaction[] {
        const trigger = TRIGGERS.find((name) => name === record.event?.interactionType);
        if (record.isDeleted || !trigger) return [];
        const action: ActionRecord = record.actions?.[0] ?? {};
        return [
            {
                index,
                trigger,
                delay: record.event?.transitionTimeout ?? 0.8,
                keyCode: record.event?.keyTrigger?.keyCodes?.[0] ?? null,
                action: actionKind(action),
                targetId: action.transitionNodeID ? this.idOf(nameOf(action.transitionNodeID)) : null,
                url: action.connectionURL ?? '',
                newTab: action.openUrlInNewTab ?? true,
                keepsScroll: action.transitionPreserveScroll ?? false,
                offset: action.overlayRelativePosition ?? null,
                transition: readTransition(action),
            },
        ];
    }

    private idOf(name: string): string | null {
        if (this.graph.getNode(name)) return name;
        for (const node of this.graph.nodes.values()) if (node.source.id === name) return node.id;
        return null;
    }

    /** The screens of a page: what lies directly on it, or in its sections. */
    screens(pageId: string): SceneNode[] {
        return this.graph.getChildren(pageId).flatMap((node) => {
            if (node.type === 'SECTION') return this.screens(node.id);
            return node.visible && SCREEN_TYPES.has(node.type) ? [node] : [];
        });
    }

    screenOf(node: SceneNode): SceneNode | null {
        for (let current: SceneNode | undefined = node; current;) {
            const parent: SceneNode | undefined = current.parentId ? this.graph.getNode(current.parentId) : undefined;
            if (parent?.type === 'CANVAS' || parent?.type === 'SECTION')
                return SCREEN_TYPES.has(current.type) ? current : null;
            current = parent;
        }
        return null;
    }

    /** Where a prototype starts, with the name of each start. */
    flows(pageId: string): { id: string; name: string }[] {
        return this.screens(pageId).flatMap((node) => {
            const start = this.field(node, 'prototypeStartingPoint');
            return start?.name ? [{ id: node.id, name: start.name }] : [];
        });
    }

    /** The other variants an instance, or a variant itself, can change to. */
    variantsFor(node: SceneNode): SceneNode[] {
        for (const layer of [node, ...this.ancestors(node)])
            for (const source of lineage(this.graph, layer)) {
                const set = source.parentId ? this.graph.getNode(source.parentId) : undefined;
                if (source.type === 'COMPONENT' && set?.type === 'COMPONENT_SET')
                    return this.graph.getChildren(set.id).filter(({ type }) => type === 'COMPONENT');
            }
        return [];
    }

    *ancestors(node: SceneNode): Generator<SceneNode> {
        for (let parent = node.parentId; parent;) {
            const layer = this.graph.getNode(parent);
            if (!layer) return;
            yield layer;
            parent = layer.parentId;
        }
    }
}

/** Playing changes layers, so it is given a design of its own. */
export function copyForPlaying(prototype: Prototype): Prototype {
    return new Prototype(extractExportGraph(prototype.graph, { scope: 'document' }).graph, prototype.fromFile);
}

const SCREEN_TYPES: ReadonlySet<string> = new Set(['FRAME', 'COMPONENT', 'INSTANCE', 'GROUP']);

function actionKind(action: ActionRecord): ActionKind | null {
    const { connectionType, navigationType = 'NAVIGATE' } = action;
    if (connectionType === 'BACK' || connectionType === 'CLOSE' || connectionType === 'URL') return connectionType;
    if (connectionType !== 'INTERNAL_NODE') return null;
    return TARGETED.find((name) => name === navigationType) ?? null;
}

function readTransition(action: ActionRecord): Transition {
    const type = action.transitionType ?? 'INSTANT_TRANSITION';
    const [, motion, side] = /^(MOVE|PUSH|SLIDE)_(?:FROM|OUT_TO)_(LEFT|RIGHT|TOP|BOTTOM)$/.exec(type) ?? [];
    const known = {
        DISSOLVE: 'DISSOLVE',
        FADE: 'DISSOLVE',
        SMART_ANIMATE: 'SMART_ANIMATE',
        MAGIC_MOVE: 'SMART_ANIMATE',
    };
    const numbers = action.easingFunction ?? [];
    let easing = easingPreset(EASINGS.find((name) => name === action.easingType) ?? 'OUT_CUBIC');
    if (action.easingType === 'CUSTOM_CUBIC' && numbers.length >= 4) {
        const [x1, y1, x2, y2] = numbers;
        easing = { easing: 'CUSTOM_CUBIC', bezier: { x1, y1, x2, y2 } };
    } else if (action.easingType === 'CUSTOM_SPRING' && numbers.length >= 3) {
        const [mass, stiffness, damping] = numbers;
        easing = { easing: 'CUSTOM_SPRING', spring: { mass, stiffness, damping, type: 'PHYSICAL' } };
    }
    return {
        motion: (motion
            ? `${motion}${type.includes('_OUT_') ? '_OUT' : ''}`
            : // Moving to a place in a long screen glides under a name of its own.
              type === 'SCROLL_ANIMATE'
              ? 'SMART_ANIMATE'
              : (known[type as keyof typeof known] ?? 'INSTANT')) as Motion,
        side: (side as Side | undefined) ?? 'RIGHT',
        duration: Math.round((action.transitionDuration ?? 0.3) * 1000) / 1000,
        easing,
    };
}

function transitionType({ motion, side }: Transition, action: ActionKind): string {
    if (motion === 'INSTANT') return 'INSTANT_TRANSITION';
    if (action === 'SCROLL_TO') return 'SCROLL_ANIMATE';
    if (motion === 'DISSOLVE' || motion === 'SMART_ANIMATE') return motion;
    return motion.endsWith('_OUT') ? `${motion}_TO_${side}` : `${motion}_FROM_${side}`;
}

/** Changes the way a design plays, each time as one step to undo. */
export class PrototypeEditing extends Prototype {
    constructor(
        private readonly editor: Editor,
        fromFile: FileFields,
    ) {
        super(editor.graph, fromFile);
    }

    /** Layers inside an instance follow their component, which is where they are changed. */
    canEdit(node: SceneNode): boolean {
        return guidOf(node.id) !== null;
    }

    /** Gives a layer drawn here the identity it will have in the file, so that others can lead to it. */
    private write(node: SceneNode, fields: Record<string, unknown>, label: string) {
        const { source } = node;
        this.editor.updateNodeWithUndo(
            node.id,
            {
                source: {
                    ...source,
                    id: source.id ?? node.id,
                    fig: { ...source.fig, rawNodeFields: { ...source.fig.rawNodeFields, ...fields } },
                },
            },
            label,
        );
    }

    set(node: SceneNode, fields: PrototypeFields) {
        this.write(node, fields as Record<string, unknown>, 'Prototype');
    }

    add(node: SceneNode, targetId: string | null = null) {
        const guid = guidOf(node.id);
        if (!guid) return;
        const fresh: Interaction = {
            index: -1,
            trigger: 'ON_CLICK',
            delay: 0.8,
            keyCode: null,
            action: 'NAVIGATE',
            targetId: null,
            url: '',
            newTab: true,
            keepsScroll: false,
            offset: null,
            transition: { motion: 'INSTANT', side: 'RIGHT', duration: 0.3, easing: easingPreset('OUT_CUBIC') },
        };
        const id = { sessionID: guid.sessionID, localID: 1_000_000 + Math.floor(Math.random() * 1_000_000_000) };
        this.put(node, { ...fresh, targetId }, { id });
    }

    change(node: SceneNode, interaction: Interaction, changes: Partial<Interaction>) {
        this.put(node, { ...interaction, ...changes }, this.records(node)[interaction.index]);
    }

    remove(node: SceneNode, interaction: Interaction) {
        this.write(
            node,
            { prototypeInteractions: this.records(node).filter((_, index) => index !== interaction.index) },
            'Prototype',
        );
    }

    private put(node: SceneNode, interaction: Interaction, saved: InteractionRecord | undefined) {
        const { action, transition, trigger } = interaction;
        const records = [...this.records(node)];
        const target = interaction.targetId ? this.graph.getNode(interaction.targetId) : undefined;
        const targetGuid = target && guidOf(target.source.id ?? target.id);
        const record: InteractionRecord = {
            stateManagementVersion: 1,
            ...saved,
            isDeleted: false,
            event: {
                ...saved?.event,
                interactionType: trigger,
                transitionTimeout: trigger === 'AFTER_TIMEOUT' ? interaction.delay : 0,
                ...(trigger === 'ON_KEY_DOWN' &&
                    interaction.keyCode !== null && {
                        keyTrigger: { triggerDevice: 'KEYBOARD', keyCodes: [interaction.keyCode] },
                    }),
            },
        };
        if (action !== null) {
            const { transitionNodeID: _target, easingFunction: _curve, ...rest } = saved?.actions?.[0] ?? {};
            const isTargeted = TARGETED.includes(action);
            const { bezier, spring } = transition.easing;
            record.actions = [
                {
                    ...rest,
                    connectionType: isTargeted ? 'INTERNAL_NODE' : action,
                    navigationType: isTargeted ? action : 'NAVIGATE',
                    ...(isTargeted && targetGuid && { transitionNodeID: targetGuid }),
                    ...(action === 'URL' && { connectionURL: interaction.url, openUrlInNewTab: interaction.newTab }),
                    transitionType: transitionType(transition, action),
                    transitionDuration: transition.duration,
                    transitionPreserveScroll: interaction.keepsScroll,
                    easingType: transition.easing.easing,
                    ...(transition.easing.easing === 'CUSTOM_CUBIC' &&
                        bezier && { easingFunction: [bezier.x1, bezier.y1, bezier.x2, bezier.y2] }),
                    ...(transition.easing.easing === 'CUSTOM_SPRING' &&
                        spring && { easingFunction: [spring.mass, spring.stiffness, spring.damping, 0] }),
                },
            ];
        }
        if (interaction.index < 0) records.push(record);
        else records[interaction.index] = record;
        const save = () => this.write(node, { prototypeInteractions: records }, 'Prototype');
        // A target drawn here has no identity in a file yet; it takes one along with the first link to it.
        if (target && !target.source.id && target.id !== node.id)
            this.editor.undo.runBatch('Prototype', () => {
                this.write(target, {}, 'Prototype');
                save();
            });
        else save();
    }
}
