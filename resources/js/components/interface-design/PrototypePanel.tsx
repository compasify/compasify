import type { SceneNode } from '@open-pencil/scene-graph';
import { easingPreset } from '@open-pencil/scene-graph/variables';
import { Play, Plus, X } from 'lucide-react';
import { useState } from 'react';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';
import { fromHex, toHex } from '@/lib/interface-design/color';
import { SCREENS } from '@/lib/interface-design/file';
import {
    ACTIONS,
    type ActionKind,
    EASINGS,
    type Interaction,
    MOTIONS,
    OVERLAY_POSITIONS,
    SIDES,
    TARGETED,
    TRIGGERS,
} from '@/lib/interface-design/prototype';
import { observed, useSession } from './engine';
import { Choose, IconButton, NumberField, Section, TextField } from './fields';

/** A number that is saved once it is settled. */
function Amount({
    value,
    onChange,
    ...props
}: { label: string; mark: string; unit?: string; min?: number; max?: number; step?: number; value: number } & {
    onChange: (value: number) => void;
}) {
    const [shown, setShown] = useState<number | null>(null);
    return (
        <NumberField
            {...props}
            value={shown ?? value}
            onPreview={setShown}
            onCommit={(next) => {
                setShown(null);
                onChange(next);
            }}
            onCancel={() => setShown(null)}
        />
    );
}

function Toggle({ label, checked, onChange }: { label: string; checked: boolean; onChange: (on: boolean) => void }) {
    return (
        <label className="flex min-h-7 items-center justify-between gap-2 text-xs text-[var(--text-secondary)]">
            {label}
            <Switch checked={checked} onCheckedChange={onChange} />
        </label>
    );
}

const KEY_NAMES: Record<number, string> = { 13: 'Enter', 27: 'Esc', 32: 'Space', 37: '←', 38: '↑', 39: '→', 40: '↓' };

function KeyField({ value, onChange }: { value: number | null; onChange: (code: number) => void }) {
    const { t } = useTranslation();
    const label = t('interface.prototype.key');
    return (
        <input
            readOnly
            aria-label={label}
            placeholder={label}
            value={value === null ? '' : (KEY_NAMES[value] ?? String.fromCharCode(value))}
            className="h-7 w-full rounded-md border border-[var(--border-default)] bg-[var(--bg-canvas)] px-2 text-xs outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-primary)]"
            onKeyDown={(event) => {
                if (event.key === 'Tab') return;
                event.preventDefault();
                event.stopPropagation();
                if (!['Shift', 'Control', 'Alt', 'Meta'].includes(event.key)) onChange(event.keyCode);
            }}
        />
    );
}

/** What a layer can lead to with an action. */
function useTargets(node: SceneNode, action: ActionKind | null): (readonly [string, string])[] {
    const { prototype, state } = useSession();
    const { graph } = prototype;
    const own = prototype.screenOf(node);
    if (action === 'SWAP_STATE') return prototype.variantsFor(node).map(({ id, name }) => [id, name]);
    if (action !== 'SCROLL_TO')
        return prototype.screens(state.currentPageId).flatMap(({ id, name }) => (id === own?.id ? [] : [[id, name]]));
    const found: [string, string][] = [];
    const visit = (parent: string, depth: number) => {
        for (const child of graph.getChildren(parent)) {
            if (found.length >= 200) return;
            if (child.id !== node.id) found.push([child.id, child.name]);
            if (depth < 3 && child.type !== 'INSTANCE') visit(child.id, depth + 1);
        }
    };
    if (own) visit(own.id, 1);
    return found;
}

const InteractionCard = observed(function InteractionCard({
    node,
    interaction,
}: {
    node: SceneNode;
    interaction: Interaction;
}) {
    const { t } = useTranslation();
    const { prototype } = useSession();
    const { action, trigger, transition } = interaction;
    const targets = useTargets(node, action);
    const change = (changes: Partial<Interaction>) => prototype.change(node, interaction, changes);
    const isTargeted = action !== null && TARGETED.includes(action);
    const moves = isTargeted && transition.motion !== 'INSTANT';
    return (
        <div className="space-y-1.5 rounded-md border border-[var(--border-default)] p-2">
            <div className="flex items-center gap-1">
                <Choose
                    label={t('interface.prototype.trigger')}
                    value={trigger}
                    options={TRIGGERS.map((key) => [key, t(`interface.prototype.on.${key}`)] as const)}
                    className="flex-1"
                    onChange={(next) => change({ trigger: next })}
                />
                <IconButton
                    icon={X}
                    label={t('interface.remove')}
                    onClick={() => prototype.remove(node, interaction)}
                />
            </div>
            {trigger === 'AFTER_TIMEOUT' && (
                <Amount
                    label={t('interface.prototype.delay')}
                    mark="⏱"
                    unit={t('interface.prototype.ms')}
                    min={1}
                    max={20000}
                    step={50}
                    value={interaction.delay * 1000}
                    onChange={(delay) => change({ delay: delay / 1000 })}
                />
            )}
            {trigger === 'ON_KEY_DOWN' && (
                <KeyField value={interaction.keyCode} onChange={(keyCode) => change({ keyCode })} />
            )}
            {action === null ? (
                <p className="text-xs text-[var(--text-muted)]">{t('interface.prototype.foreign')}</p>
            ) : (
                <Choose
                    label={t('interface.prototype.action')}
                    value={action}
                    options={ACTIONS.map((key) => [key, t(`interface.prototype.do.${key}`)] as const)}
                    onChange={(next) => change({ action: next, targetId: null })}
                />
            )}
            {isTargeted &&
                (targets.length > 0 ? (
                    <Choose
                        label={t('interface.prototype.target')}
                        value={interaction.targetId}
                        options={targets}
                        onChange={(targetId) => change({ targetId })}
                    />
                ) : (
                    <p className="text-xs text-[var(--text-muted)]">
                        {t(
                            action === 'SWAP_STATE'
                                ? 'interface.prototype.noVariants'
                                : 'interface.prototype.noTargets',
                        )}
                    </p>
                ))}
            {action === 'URL' && (
                <TextField
                    label={t('interface.prototype.url')}
                    placeholder="https://"
                    value={interaction.url}
                    onCommit={(url) =>
                        change({
                            url:
                                url.trim() === '' || /^[a-z]+:/i.test(url.trim())
                                    ? url.trim()
                                    : `https://${url.trim()}`,
                        })
                    }
                />
            )}
            {isTargeted && (
                <>
                    <Choose
                        label={t('interface.prototype.motion')}
                        value={transition.motion}
                        options={MOTIONS.map((key) => [key, t(`interface.prototype.move.${key}`)] as const)}
                        onChange={(motion) => change({ transition: { ...transition, motion } })}
                    />
                    {moves && !['DISSOLVE', 'SMART_ANIMATE'].includes(transition.motion) && (
                        <Choose
                            label={t('interface.prototype.side')}
                            value={transition.side}
                            options={SIDES.map((key) => [key, t(`interface.prototype.from.${key}`)] as const)}
                            onChange={(side) => change({ transition: { ...transition, side } })}
                        />
                    )}
                    {moves && (
                        <div className="grid grid-cols-2 gap-1.5">
                            <Choose
                                label={t('interface.prototype.easing')}
                                value={EASINGS.find((key) => key === transition.easing.easing) ?? null}
                                options={EASINGS.map((key) => [key, t(`interface.prototype.ease.${key}`)] as const)}
                                onChange={(key) => change({ transition: { ...transition, easing: easingPreset(key) } })}
                            />
                            <Amount
                                label={t('interface.prototype.duration')}
                                mark="⏱"
                                unit={t('interface.prototype.ms')}
                                min={1}
                                max={10000}
                                step={50}
                                value={transition.duration * 1000}
                                onChange={(ms) => change({ transition: { ...transition, duration: ms / 1000 } })}
                            />
                        </div>
                    )}
                </>
            )}
            {action === 'NAVIGATE' && (
                <Toggle
                    label={t('interface.prototype.keepsScroll')}
                    checked={interaction.keepsScroll}
                    onChange={(keepsScroll) => change({ keepsScroll })}
                />
            )}
        </div>
    );
});

const Overlay = observed(function Overlay({ node }: { node: SceneNode }) {
    const { t } = useTranslation();
    const { prototype } = useSession();
    const look = prototype.field(node, 'overlayBackgroundAppearance');
    const color = look?.backgroundColor ?? { r: 0, g: 0, b: 0, a: 0.4 };
    const isDimmed = look?.backgroundType === 'SOLID_COLOR';
    const setLook = (backgroundColor: typeof color, on = true) =>
        prototype.set(node, {
            overlayBackgroundAppearance: { backgroundType: on ? 'SOLID_COLOR' : 'NONE', backgroundColor },
        });
    return (
        <Section title={t('interface.prototype.overlay')}>
            <Choose
                label={t('interface.prototype.overlayPosition')}
                value={prototype.field(node, 'overlayPositionType') ?? 'CENTER'}
                options={OVERLAY_POSITIONS.map((key) => [key, t(`interface.prototype.place.${key}`)] as const)}
                onChange={(overlayPositionType) => prototype.set(node, { overlayPositionType })}
            />
            <Toggle
                label={t('interface.prototype.closeOutside')}
                checked={prototype.field(node, 'overlayBackgroundInteraction') === 'CLOSE_ON_CLICK_OUTSIDE'}
                onChange={(on) =>
                    prototype.set(node, { overlayBackgroundInteraction: on ? 'CLOSE_ON_CLICK_OUTSIDE' : 'NONE' })
                }
            />
            <Toggle
                label={t('interface.prototype.backdrop')}
                checked={isDimmed}
                onChange={(on) => setLook(color, on)}
            />
            {isDimmed && (
                <div className="grid grid-cols-2 gap-1.5">
                    <TextField
                        label={t('interface.paint.hex')}
                        value={toHex(color)}
                        onCommit={(text) => {
                            const read = fromHex(text);
                            if (read) setLook({ ...read, a: color.a });
                        }}
                    />
                    <Amount
                        label={t('interface.paint.opacity')}
                        mark="◐"
                        unit="%"
                        min={0}
                        max={100}
                        value={color.a * 100}
                        onChange={(a) => setLook({ ...color, a: a / 100 })}
                    />
                </div>
            )}
        </Section>
    );
});

const PageSettings = observed(function PageSettings({ onPlay }: { onPlay: (id: string) => void }) {
    const { t } = useTranslation();
    const { editor, prototype, state } = useSession();
    void state.sceneVersion;
    const page = editor.graph.getNode(state.currentPageId);
    if (!page) return null;
    const flows = prototype.flows(page.id);
    const size = prototype.field(page, 'prototypeDevice')?.size;
    const devices = Object.entries(SCREENS);
    const device = devices.find(([, { width, height }]) => width === size?.x && height === size.y)?.[0];
    return (
        <>
            <Section title={t('interface.prototype.flows')}>
                {flows.map(({ id, name }) => (
                    <div key={id} className="flex items-center gap-1">
                        <button
                            type="button"
                            className="h-7 min-w-0 flex-1 truncate rounded-md px-1.5 text-left text-xs hover:bg-[var(--bg-hover)]"
                            onClick={() => {
                                editor.select([id]);
                                editor.zoomToSelection();
                            }}
                        >
                            {name}
                        </button>
                        <IconButton icon={Play} label={t('interface.prototype.play')} onClick={() => onPlay(id)} />
                    </div>
                ))}
                {flows.length === 0 && (
                    <p className="text-xs text-[var(--text-muted)]">{t('interface.prototype.hint')}</p>
                )}
            </Section>
            <Section title={t('interface.prototype.device')}>
                <Choose
                    label={t('interface.prototype.device')}
                    value={size?.x ? (device ?? null) : 'none'}
                    options={[
                        ['none', t('interface.prototype.noDevice')],
                        ...devices.map(
                            ([key, { name, width, height }]) => [key, `${name} · ${width} × ${height}`] as const,
                        ),
                    ]}
                    onChange={(key) => {
                        const chosen = devices.find(([name]) => name === key)?.[1];
                        prototype.set(page, {
                            prototypeDevice: chosen
                                ? { type: 'CUSTOM', size: { x: chosen.width, y: chosen.height } }
                                : { type: 'NONE', size: { x: 0, y: 0 } },
                        });
                    }}
                />
            </Section>
        </>
    );
});

const SCROLLS = ['NONE', 'VERTICAL', 'HORIZONTAL', 'BOTH'] as const;
const BEHAVIORS = ['SCROLLS', 'FIXED_WHEN_CHILD_OF_SCROLLING_FRAME', 'STICKY_SCROLLS'] as const;

/** How the selected layer plays; with nothing selected, how the page does. */
export const PrototypePanel = observed(function PrototypePanel({ onPlay }: { onPlay: (id: string) => void }) {
    const { t } = useTranslation();
    const { editor, prototype, state } = useSession();
    void state.sceneVersion;
    if (state.selectedIds.size === 0) return <PageSettings onPlay={onPlay} />;
    const node = editor.graph.getNode([...state.selectedIds][0]);
    const screen = node && prototype.screenOf(node);
    if (!node || !screen || state.selectedIds.size > 1)
        return (
            <p className="p-3 text-xs text-[var(--text-muted)]">
                {t(state.selectedIds.size > 1 ? 'interface.prototype.onlyOne' : 'interface.prototype.outside')}
            </p>
        );
    if (!prototype.canEdit(node))
        return <p className="p-3 text-xs text-[var(--text-muted)]">{t('interface.prototype.inInstance')}</p>;
    const isScreen = screen.id === node.id;
    const start = prototype.field(node, 'prototypeStartingPoint')?.name;
    const parent = node.parentId ? editor.graph.getNode(node.parentId) : undefined;
    const isInScroller = parent !== undefined && !isScreen && (parent.id === screen.id || !!scrolls(parent));
    function scrolls(frame: SceneNode) {
        const direction = prototype.field(frame, 'scrollDirection');
        return direction && direction !== 'NONE';
    }
    return (
        <>
            {isScreen && (
                <Section
                    title={t('interface.prototype.start')}
                    actions={
                        <IconButton
                            icon={start ? X : Plus}
                            label={t(start ? 'interface.remove' : 'interface.add')}
                            onClick={() =>
                                prototype.set(node, {
                                    prototypeStartingPoint: {
                                        name: start
                                            ? ''
                                            : t('interface.prototype.flowName', {
                                                  number: prototype.flows(state.currentPageId).length + 1,
                                              }),
                                    },
                                })
                            }
                        />
                    }
                >
                    {start && (
                        <div className="flex items-center gap-1">
                            <TextField
                                label={t('interface.prototype.flow')}
                                value={start}
                                onCommit={(name) => prototype.set(node, { prototypeStartingPoint: { name } })}
                            />
                            <IconButton
                                icon={Play}
                                label={t('interface.prototype.play')}
                                onClick={() => onPlay(node.id)}
                            />
                        </div>
                    )}
                </Section>
            )}
            <Section
                title={t('interface.prototype.interactions')}
                actions={<IconButton icon={Plus} label={t('interface.add')} onClick={() => prototype.add(node)} />}
            >
                {prototype.interactions(node).map((interaction) => (
                    <InteractionCard key={`${node.id} ${interaction.index}`} node={node} interaction={interaction} />
                ))}
                {prototype.interactions(node).length === 0 && (
                    <p className="text-xs text-[var(--text-muted)]">{t('interface.prototype.dragHint')}</p>
                )}
            </Section>
            {(node.childIds.length > 0 || isInScroller) && (
                <Section title={t('interface.prototype.scrolling')}>
                    {node.childIds.length > 0 && (
                        <Choose
                            label={t('interface.prototype.overflow')}
                            value={prototype.field(node, 'scrollDirection') ?? 'NONE'}
                            options={SCROLLS.map((key) => [key, t(`interface.prototype.scroll.${key}`)] as const)}
                            onChange={(scrollDirection) => prototype.set(node, { scrollDirection })}
                        />
                    )}
                    {isInScroller && (
                        <Choose
                            label={t('interface.prototype.behavior')}
                            value={prototype.field(node, 'scrollBehavior') ?? 'SCROLLS'}
                            options={BEHAVIORS.map((key) => [key, t(`interface.prototype.stay.${key}`)] as const)}
                            onChange={(scrollBehavior) => prototype.set(node, { scrollBehavior })}
                        />
                    )}
                </Section>
            )}
            {isScreen && <Overlay node={node} />}
        </>
    );
});
