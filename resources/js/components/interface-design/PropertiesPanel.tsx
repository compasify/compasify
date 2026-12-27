import type { BlendMode, Effect, Fill, Stroke } from '@open-pencil/scene-graph';
import { useAppearance } from '@open-pencil/vue/controls/appearance';
import { useComponentProperties } from '@open-pencil/vue/controls/component-props';
import { useConstraints } from '@open-pencil/vue/controls/constraints';
import { useEffectsControls } from '@open-pencil/vue/controls/effects';
import { useFillControls } from '@open-pencil/vue/controls/fill';
import { useLayout } from '@open-pencil/vue/controls/layout';
import { useMask } from '@open-pencil/vue/controls/mask';
import { useVariableModes } from '@open-pencil/vue/controls/variable-modes';
import { MIXED, type MixedValue } from '@open-pencil/vue/controls/node-props';
import { usePosition } from '@open-pencil/vue/controls/position';
import { useEditorPropertyList } from '@open-pencil/vue/controls/property-list';
import { useSelectionColors } from '@open-pencil/vue/controls/selection-colors';
import { useStrokeControls } from '@open-pencil/vue/controls/stroke';
import {
    AlignCenterHorizontal,
    AlignCenterVertical,
    AlignEndHorizontal,
    AlignEndVertical,
    AlignStartHorizontal,
    AlignStartVertical,
    ArrowDown,
    ArrowRight,
    Blend,
    Eye,
    EyeOff,
    FlipHorizontal2,
    FlipVertical2,
    Grid2x2,
    Link2,
    Link2Off,
    Minus,
    MoveHorizontal,
    MoveVertical,
    Plus,
    RotateCw,
    Scan,
    Settings2,
    SquareRoundCorner,
    X,
} from 'lucide-react';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Switch } from '@/components/ui/switch';
import { type TranslationKey, useTranslation } from '@/i18n';
import { en } from '@/i18n/en';
import { statusPlacement } from '@open-pencil/scene-graph/statuses';
import { fromHex, toHex } from '@/lib/interface-design/color';
import { cn } from '@/lib/utils';
import { observed, useEngine, useInterfaceEditor, useSession } from './engine';
import { ExportSection } from './ExportSection';
import { Choose, IconButton, IconChoice, NumberField, Section, TextField } from './fields';
import { PaintSwatch } from './PaintField';
import { GuidesSection } from './GuidesSection';
import { SharedStyle } from './SharedStyle';
import { VariablePicker } from './VariablePicker';
import { TextSection } from './TextSection';

const PositionSection = observed(function PositionSection() {
    const { t } = useTranslation();
    const position = useEngine(() => {
        const logic = usePosition();
        return { ...logic, x: logic.panelProp('x'), y: logic.panelProp('y'), rotation: logic.panelProp('rotation') };
    });
    const constraints = useEngine(useConstraints);
    const { align, updateProp, commitProp, cancelProp } = position;
    const placed = position.inAutoLayout.value && !position.ignoresAutoLayout.value;
    const field = (key: 'x' | 'y' | 'rotation') => ({
        value: position[key].value as MixedValue<number>,
        onPreview: (value: number) => updateProp(key, value),
        onCommit: (value: number, previous: number) => commitProp(key, value, previous),
        onCancel: () => cancelProp(key),
    });
    return (
        <Section
            title={t('interface.position.title')}
            actions={
                position.inAutoLayout.value && (
                    <IconButton
                        icon={Scan}
                        label={t('interface.position.ignoreAutoLayout')}
                        active={position.ignoresAutoLayout.value}
                        onClick={position.toggleIgnoreAutoLayout}
                    />
                )
            }
        >
            <div className="flex justify-between">
                {(
                    [
                        [AlignStartVertical, 'left', 'horizontal', 'min'],
                        [AlignCenterVertical, 'center', 'horizontal', 'center'],
                        [AlignEndVertical, 'right', 'horizontal', 'max'],
                        [AlignStartHorizontal, 'top', 'vertical', 'min'],
                        [AlignCenterHorizontal, 'middle', 'vertical', 'center'],
                        [AlignEndHorizontal, 'bottom', 'vertical', 'max'],
                    ] as const
                ).map(([icon, name, axis, at]) => (
                    <IconButton
                        key={name}
                        icon={icon}
                        label={t(`interface.position.align.${name}`)}
                        onClick={() => align(axis, at)}
                    />
                ))}
            </div>
            <div className="grid grid-cols-2 gap-1.5">
                <NumberField label={t('interface.position.x')} mark="X" disabled={placed} {...field('x')} />
                <NumberField label={t('interface.position.y')} mark="Y" disabled={placed} {...field('y')} />
                <NumberField
                    label={t('interface.position.rotation')}
                    mark={<RotateCw className="h-3 w-3" />}
                    unit="°"
                    disabled={!position.rotates.value}
                    {...field('rotation')}
                />
                <div className="flex justify-end">
                    <IconButton
                        icon={FlipHorizontal2}
                        label={t('interface.command.flipHorizontal')}
                        onClick={() => position.flip('horizontal')}
                    />
                    <IconButton
                        icon={FlipVertical2}
                        label={t('interface.command.flipVertical')}
                        onClick={() => position.flip('vertical')}
                    />
                </div>
            </div>
            {constraints.active.value && (
                <div className="grid grid-cols-2 gap-1.5">
                    {(['horizontal', 'vertical'] as const).map((axis) => (
                        <Choose
                            key={axis}
                            label={t(`interface.position.constraint.${axis}`)}
                            value={constraints[axis].value}
                            options={(['MIN', 'MAX', 'STRETCH', 'CENTER', 'SCALE'] as const).map(
                                (kind) => [kind, t(`interface.position.${axis}.${kind}`)] as const,
                            )}
                            onChange={(kind) => constraints.setAxis(axis, kind)}
                        />
                    ))}
                </div>
            )}
        </Section>
    );
});

const LIMITS = ['minWidth', 'maxWidth', 'minHeight', 'maxHeight'] as const;

const LayoutSection = observed(function LayoutSection() {
    const { t } = useTranslation();
    const editor = useInterfaceEditor();
    const layout = useEngine(useLayout);
    const size = useEngine(() => {
        const logic = usePosition();
        return { ...logic, width: logic.panelProp('width'), height: logic.panelProp('height') };
    });
    void editor.state.sceneVersion;
    const node = layout.node.value;
    if (!node) {
        const change = (axis: 'width' | 'height') => ({
            value: size[axis].value as MixedValue<number>,
            min: 1,
            onPreview: (value: number) => size.updateProp(axis, value),
            onCommit: (value: number, previous: number) => size.commitProp(axis, value, previous),
            onCancel: () => size.cancelProp(axis),
        });
        return (
            <Section title={t('interface.layout.title')}>
                <div className="grid grid-cols-2 gap-1.5">
                    <NumberField label={t('interface.layout.width')} mark="W" {...change('width')} />
                    <NumberField label={t('interface.layout.height')} mark="H" {...change('height')} />
                </div>
            </Section>
        );
    }
    const container = ['FRAME', 'COMPONENT', 'COMPONENT_SET', 'INSTANCE'].includes(node.type);
    const mode = node.layoutMode;
    const sizing = { width: layout.widthSizing.value, height: layout.heightSizing.value };
    const options = { width: layout.widthSizingOptions.value, height: layout.heightSizingOptions.value };
    const number = (key: Parameters<typeof layout.updateProp>[0]) => ({
        value: Number(node[key] ?? 0),
        min: 0,
        onPreview: (value: number) => layout.updateProp(key, value),
        onCommit: (value: number, previous: number) => layout.commitProp(key, value, previous),
        onCancel: layout.cancelPreview,
    });
    const isPaddingSplit = layout.showIndividualPadding.value || !layout.hasSymmetricPadding.value;
    return (
        <Section
            title={t(mode === 'NONE' ? 'interface.layout.title' : 'interface.layout.auto')}
            actions={
                <>
                    {layout.aspectRatioLockable.value && (
                        <IconButton
                            icon={layout.aspectRatioLocked.value ? Link2 : Link2Off}
                            label={t('interface.layout.lockRatio')}
                            active={layout.aspectRatioLocked.value}
                            onClick={layout.toggleAspectRatioLock}
                        />
                    )}
                    {LIMITS.some((limit) => node[limit] == null) && (
                        <Popover>
                            <PopoverTrigger asChild>
                                <button
                                    type="button"
                                    aria-label={t('interface.layout.limits')}
                                    title={t('interface.layout.limits')}
                                    className="flex h-7 w-7 items-center justify-center rounded-md text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                                >
                                    <Settings2 className="h-3.5 w-3.5" />
                                </button>
                            </PopoverTrigger>
                            <PopoverContent className="w-48 p-1">
                                {LIMITS.filter((limit) => node[limit] == null).map((limit) => (
                                    <button
                                        key={limit}
                                        type="button"
                                        className="block w-full rounded px-2 py-1.5 text-left text-xs hover:bg-[var(--bg-hover)]"
                                        onClick={() => layout.addSizeLimit(limit)}
                                    >
                                        {t(`interface.layout.${limit}`)}
                                    </button>
                                ))}
                            </PopoverContent>
                        </Popover>
                    )}
                </>
            }
        >
            {container && (
                <IconChoice
                    label={t('interface.layout.flow')}
                    value={mode}
                    options={[
                        ['NONE', X, t('interface.layout.mode.NONE')],
                        ['VERTICAL', ArrowDown, t('interface.layout.mode.VERTICAL')],
                        ['HORIZONTAL', ArrowRight, t('interface.layout.mode.HORIZONTAL')],
                        ['GRID', Grid2x2, t('interface.layout.mode.GRID')],
                    ]}
                    onChange={(next) => editor.setLayoutMode(node.id, next)}
                />
            )}
            <div className="grid grid-cols-2 gap-1.5">
                {(['width', 'height'] as const).map((axis) => (
                    <div key={axis} className="space-y-1.5">
                        <NumberField
                            label={t(`interface.layout.${axis}`)}
                            mark={axis === 'width' ? 'W' : 'H'}
                            value={node[axis]}
                            min={0}
                            follows={[axis]}
                            onPreview={(value) => layout.updateAxisSize(axis, value)}
                            onCommit={(value, previous) => layout.commitAxisSize(axis, value, previous)}
                            onCancel={layout.cancelPreview}
                        />
                        {options[axis].length > 1 && (
                            <Choose
                                label={t(`interface.layout.${axis}Sizing`)}
                                value={sizing[axis]}
                                options={options[axis].map(
                                    ({ value }) => [value, t(`interface.layout.sizing.${value}`)] as const,
                                )}
                                onChange={(value) => layout.setAxisSizing(axis, value)}
                            />
                        )}
                    </div>
                ))}
            </div>
            {LIMITS.filter((limit) => node[limit] != null).map((limit) => (
                <div key={limit} className="flex items-center gap-1.5">
                    <span className="flex-1 truncate text-xs text-[var(--text-secondary)]">
                        {t(`interface.layout.${limit}`)}
                    </span>
                    <NumberField
                        className="w-24"
                        label={t(`interface.layout.${limit}`)}
                        mark="↔"
                        min={0}
                        value={node[limit] ?? 0}
                        follows={[limit]}
                        onPreview={(value) => layout.updateSizeLimit(limit, value)}
                        onCommit={(value, previous) => layout.commitSizeLimit(limit, value, previous)}
                        onCancel={layout.cancelPreview}
                    />
                    <IconButton
                        icon={Minus}
                        label={t('interface.layout.removeLimit')}
                        onClick={() => layout.removeSizeLimit(limit)}
                    />
                </div>
            ))}
            {layout.isFlex.value && (
                <div className="flex gap-1.5">
                    <div
                        role="group"
                        aria-label={t('interface.layout.alignment')}
                        className="grid h-[4.125rem] w-[5.5rem] shrink-0 grid-cols-3 rounded-md border border-[var(--border-default)] bg-[var(--bg-canvas)] p-1"
                    >
                        {layout.alignGrid.value.map(({ primary, counter }) => {
                            const active =
                                node.counterAxisAlign === counter &&
                                (layout.gapAuto.value || node.primaryAxisAlign === primary);
                            return (
                                <button
                                    key={`${primary}${counter}`}
                                    type="button"
                                    aria-label={`${t(`interface.layout.at.${primary as 'MIN'}`)} / ${t(`interface.layout.at.${counter as 'MIN'}`)}`}
                                    aria-pressed={active}
                                    className="group flex items-center justify-center rounded hover:bg-[var(--bg-hover)]"
                                    onClick={() => layout.setAlignment(primary, counter)}
                                >
                                    <span
                                        className={cn(
                                            'h-1 w-1 rounded-full bg-[var(--text-muted)]',
                                            active && 'h-2.5 w-2.5 rounded-sm bg-[var(--accent-primary)]',
                                        )}
                                    />
                                </button>
                            );
                        })}
                    </div>
                    <div className="min-w-0 flex-1 space-y-1.5">
                        <NumberField
                            label={t('interface.layout.gap')}
                            mark={
                                mode === 'VERTICAL' ? (
                                    <MoveVertical className="h-3 w-3" />
                                ) : (
                                    <MoveHorizontal className="h-3 w-3" />
                                )
                            }
                            disabled={layout.gapAuto.value}
                            follows={layout.gapAuto.value ? undefined : ['itemSpacing']}
                            {...number('itemSpacing')}
                            min={-Infinity}
                        />
                        <label className="flex h-7 items-center justify-between text-xs text-[var(--text-secondary)]">
                            {t('interface.layout.gapAuto')}
                            <Switch checked={layout.gapAuto.value} onCheckedChange={layout.setGapAuto} />
                        </label>
                    </div>
                </div>
            )}
            {layout.isFlex.value && mode === 'HORIZONTAL' && (
                <label className="flex h-7 items-center justify-between text-xs text-[var(--text-secondary)]">
                    {t('interface.layout.wrap')}
                    <Switch
                        checked={node.layoutWrap === 'WRAP'}
                        onCheckedChange={(on) =>
                            editor.updateNodeWithUndo(node.id, { layoutWrap: on ? 'WRAP' : 'NO_WRAP' }, 'Change wrap')
                        }
                    />
                </label>
            )}
            {layout.isGrid.value && (
                <>
                    {(['gridTemplateColumns', 'gridTemplateRows'] as const).map((prop) => (
                        <div key={prop} className="space-y-1.5">
                            <div className="flex items-center justify-between text-xs text-[var(--text-secondary)]">
                                {t(`interface.layout.${prop}`)}
                                <IconButton
                                    icon={Plus}
                                    label={t('interface.layout.addTrack')}
                                    onClick={() => layout.addTrack(prop)}
                                />
                            </div>
                            {node[prop].map((track, index) => (
                                // eslint-disable-next-line react/no-array-index-key -- tracks have no other name
                                <div key={index} className="flex gap-1.5">
                                    <Choose
                                        label={t('interface.layout.trackSizing')}
                                        value={track.sizing}
                                        options={(['FR', 'FIXED', 'AUTO'] as const).map(
                                            (kind) => [kind, t(`interface.layout.track.${kind}`)] as const,
                                        )}
                                        onChange={(kind) => layout.updateGridTrack(prop, index, { sizing: kind })}
                                    />
                                    <NumberField
                                        className="w-20 shrink-0"
                                        label={t('interface.layout.trackSize')}
                                        mark="↔"
                                        min={0}
                                        disabled={track.sizing === 'AUTO'}
                                        value={track.value}
                                        onPreview={(value) => layout.updateGridTrack(prop, index, { value })}
                                    />
                                    <IconButton
                                        icon={Minus}
                                        label={t('interface.layout.removeTrack')}
                                        disabled={node[prop].length <= 1}
                                        onClick={() => layout.removeTrack(prop, index)}
                                    />
                                </div>
                            ))}
                        </div>
                    ))}
                    <div className="grid grid-cols-2 gap-1.5">
                        <NumberField
                            label={t('interface.layout.columnGap')}
                            mark={<MoveHorizontal className="h-3 w-3" />}
                            {...number('gridColumnGap')}
                        />
                        <NumberField
                            label={t('interface.layout.rowGap')}
                            mark={<MoveVertical className="h-3 w-3" />}
                            {...number('gridRowGap')}
                        />
                    </div>
                </>
            )}
            {mode !== 'NONE' && (
                <div className="flex gap-1.5">
                    <div className="grid min-w-0 flex-1 grid-cols-2 gap-1.5">
                        {isPaddingSplit ? (
                            (['paddingLeft', 'paddingTop', 'paddingRight', 'paddingBottom'] as const).map((side) => (
                                <NumberField
                                    key={side}
                                    label={t(`interface.layout.${side}`)}
                                    mark={
                                        { paddingLeft: '←', paddingTop: '↑', paddingRight: '→', paddingBottom: '↓' }[
                                            side
                                        ]
                                    }
                                    follows={[side]}
                                    {...number(side)}
                                />
                            ))
                        ) : (
                            <>
                                <NumberField
                                    label={t('interface.layout.paddingHorizontal')}
                                    mark="↔"
                                    min={0}
                                    value={node.paddingLeft}
                                    follows={['paddingLeft', 'paddingRight']}
                                    onPreview={layout.setHorizontalPadding}
                                    onCommit={layout.commitHorizontalPadding}
                                    onCancel={layout.cancelPreview}
                                />
                                <NumberField
                                    label={t('interface.layout.paddingVertical')}
                                    mark="↕"
                                    min={0}
                                    value={node.paddingTop}
                                    follows={['paddingTop', 'paddingBottom']}
                                    onPreview={layout.setVerticalPadding}
                                    onCommit={layout.commitVerticalPadding}
                                    onCancel={layout.cancelPreview}
                                />
                            </>
                        )}
                    </div>
                    <IconButton
                        icon={Scan}
                        label={t('interface.layout.eachSide')}
                        active={isPaddingSplit}
                        onClick={layout.toggleIndividualPadding}
                    />
                </div>
            )}
            {container && (
                <label className="flex h-7 items-center justify-between text-xs text-[var(--text-secondary)]">
                    {t('interface.layout.clip')}
                    <Switch
                        checked={node.clipsContent}
                        onCheckedChange={(clipsContent) =>
                            editor.updateNodeWithUndo(node.id, { clipsContent }, 'Change clip content')
                        }
                    />
                </label>
            )}
        </Section>
    );
});

const BLENDS = [
    'PASS_THROUGH',
    'NORMAL',
    'DARKEN',
    'MULTIPLY',
    'LINEAR_BURN',
    'COLOR_BURN',
    'LIGHTEN',
    'SCREEN',
    'LINEAR_DODGE',
    'COLOR_DODGE',
    'OVERLAY',
    'SOFT_LIGHT',
    'HARD_LIGHT',
    'DIFFERENCE',
    'EXCLUSION',
    'HUE',
    'SATURATION',
    'COLOR',
    'LUMINOSITY',
] as const satisfies readonly BlendMode[];

const CORNERS = ['topLeftRadius', 'topRightRadius', 'bottomLeftRadius', 'bottomRightRadius'] as const;

/** Whether a screen or section is ready to be built, for those who build it. */
const StatusSection = observed(function StatusSection() {
    const { t } = useTranslation();
    const { editor, state } = useSession();
    void state.sceneVersion;
    const ids = [...state.selectedIds];
    const nodes = ids.flatMap((id) => editor.graph.getNode(id) ?? []);
    if (nodes.length === 0 || !nodes.every((node) => statusPlacement(editor.graph, node) === 'ok')) return null;
    const shown = nodes.map(({ id }) => editor.getShownStatus(id)?.id ?? NO_STATUS);
    const nameOf = ({ id, name }: { id: string; name: string }) =>
        id in en.interface.status.kinds ? t(`interface.status.kinds.${id}` as TranslationKey) : name;
    return (
        <Section title={t('interface.status.title')}>
            <Choose
                label={t('interface.status.title')}
                value={shown.every((id) => id === shown[0]) ? (shown[0] ?? NO_STATUS) : MIXED}
                options={[
                    [NO_STATUS, t('interface.status.none')],
                    ...editor.statusWorkflow().states.map((status) => [status.id, nameOf(status)] as const),
                ]}
                onChange={(id) => editor.setStatus(ids, id === NO_STATUS ? null : id)}
            />
        </Section>
    );
});

const AppearanceSection = observed(function AppearanceSection() {
    const { t } = useTranslation();
    const look = useEngine(useAppearance);
    const mask = useEngine(useMask);
    const { sceneVersion } = useInterfaceEditor().state;
    void sceneVersion;
    const node = look.nodes.value[0];
    const isHidden = look.visibilityState.value === 'hidden';
    return (
        <Section
            title={t('interface.appearance.title')}
            actions={
                <IconButton
                    icon={isHidden ? EyeOff : Eye}
                    label={t(isHidden ? 'interface.layers.show' : 'interface.layers.hide')}
                    onClick={look.toggleVisibility}
                />
            }
        >
            <div className="grid grid-cols-2 gap-1.5">
                <NumberField
                    label={t('interface.paint.opacity')}
                    mark={<Blend className="h-3 w-3" />}
                    unit="%"
                    min={0}
                    max={100}
                    value={look.opacityPercent.value}
                    follows={['opacity']}
                    onPreview={(value) => look.updateProp('opacity', value / 100)}
                    onCommit={(value, previous) => look.commitProp('opacity', value / 100, previous / 100)}
                    onCancel={() => look.cancelProp('opacity')}
                />
                {look.hasCornerRadius.value && (
                    <div className="flex gap-0.5">
                        <NumberField
                            className="flex-1"
                            label={t('interface.appearance.radius')}
                            mark={<SquareRoundCorner className="h-3 w-3" />}
                            min={0}
                            disabled={look.cornerRadiusDisabled.value}
                            value={look.cornerRadiusValue.value}
                            follows={look.splitsCorners.value ? CORNERS : ['cornerRadius']}
                            onPreview={look.updateUniformRadius}
                            onCommit={look.commitUniformRadius}
                            onCancel={look.cancelUniformRadius}
                        />
                        {look.splitsCorners.value && (
                            <IconButton
                                icon={Scan}
                                label={t('interface.appearance.eachCorner')}
                                active={look.showIndependentCorners.value}
                                onClick={look.toggleIndependentCorners}
                            />
                        )}
                    </div>
                )}
            </div>
            {look.hasCornerRadius.value && look.showIndependentCorners.value && node && (
                <div className="grid grid-cols-2 gap-1.5">
                    {CORNERS.map((corner) => (
                        <NumberField
                            key={corner}
                            label={t(`interface.appearance.${corner}`)}
                            mark={
                                {
                                    topLeftRadius: '◜',
                                    topRightRadius: '◝',
                                    bottomLeftRadius: '◟',
                                    bottomRightRadius: '◞',
                                }[corner]
                            }
                            min={0}
                            value={node[corner]}
                            follows={[corner]}
                            onPreview={(value) => look.updateCornerProp(corner, value)}
                            onCommit={(value, previous) => look.commitCornerProp(corner, value, previous)}
                            onCancel={() => look.cancelCornerProp(corner)}
                        />
                    ))}
                </div>
            )}
            {(look.hasPointCount.value || look.hasStarRatio.value) && (
                <div className="grid grid-cols-2 gap-1.5">
                    {look.hasPointCount.value && (
                        <NumberField
                            label={t('interface.appearance.points')}
                            mark="#"
                            min={3}
                            max={60}
                            value={look.pointCount.value}
                            onPreview={(value) => look.updateProp('pointCount', Math.round(value))}
                            onCommit={(value, previous) => look.commitProp('pointCount', Math.round(value), previous)}
                            onCancel={() => look.cancelProp('pointCount')}
                        />
                    )}
                    {look.hasStarRatio.value && (
                        <NumberField
                            label={t('interface.appearance.ratio')}
                            mark="★"
                            unit="%"
                            min={0}
                            max={100}
                            value={look.starRatioPercent.value}
                            onPreview={(value) => look.updateProp('starInnerRadius', value / 100)}
                            onCommit={(value, previous) =>
                                look.commitProp('starInnerRadius', value / 100, previous / 100)
                            }
                            onCancel={() => look.cancelProp('starInnerRadius')}
                        />
                    )}
                </div>
            )}
            {look.hasCornerRadius.value && (
                <NumberField
                    label={t('interface.appearance.smoothing')}
                    mark={<SquareRoundCorner className="h-3 w-3" />}
                    unit="%"
                    min={0}
                    max={100}
                    value={look.cornerSmoothingPercent.value}
                    onPreview={(value) => look.updateProp('cornerSmoothing', value / 100)}
                    onCommit={(value, previous) => look.commitProp('cornerSmoothing', value / 100, previous / 100)}
                    onCancel={() => look.cancelProp('cornerSmoothing')}
                />
            )}
            {mask.active.value && (
                <Choose
                    label={t('interface.mask.title')}
                    value={mask.maskType.value}
                    options={(['ALPHA', 'VECTOR', 'LUMINANCE'] as const).map(
                        (type) => [type, t(`interface.mask.${type}`)] as const,
                    )}
                    onChange={mask.setMaskType}
                />
            )}
            <Choose
                label={t('interface.appearance.blend')}
                value={look.blendModeValue.value}
                options={BLENDS.map((mode) => [mode, t(`interface.blend.${mode}`)] as const)}
                onChange={look.setBlendMode}
            />
        </Section>
    );
});

/** One paint: its swatch, its color written out, its opacity, and whether it shows. */
function PaintRow({
    paint,
    onPatch,
    onDone,
    onToggle,
    onRemove,
}: {
    paint: Fill;
    onPatch: (changes: Partial<Fill>) => void;
    onDone: () => void;
    onToggle: () => void;
    onRemove: () => void;
}) {
    const { t } = useTranslation();
    const name =
        paint.type === 'SOLID' || paint.type === 'IMAGE' || paint.type.startsWith('GRADIENT')
            ? t(`interface.paint.kinds.${paint.type as 'SOLID'}`)
            : paint.type;
    return (
        <div className={cn('flex items-center gap-0.5', !paint.visible && 'opacity-50')}>
            <PaintSwatch paint={paint} label={name} onChange={onPatch} onDone={onDone} />
            {paint.type === 'SOLID' ? (
                <TextField
                    label={t('interface.paint.hex')}
                    value={toHex(paint.color)}
                    className="min-w-0 flex-1 px-1 font-mono tracking-tighter"
                    onCommit={(text) => {
                        const color = fromHex(text);
                        if (color) onPatch({ color: { ...color, a: 1 }, ...(color.a < 1 && { opacity: color.a }) });
                        onDone();
                    }}
                />
            ) : (
                <span className="min-w-0 flex-1 truncate px-1 text-xs text-[var(--text-secondary)]">{name}</span>
            )}
            <NumberField
                className="w-[3.75rem] shrink-0"
                label={t('interface.paint.opacity')}
                mark="%"
                min={0}
                max={100}
                value={paint.opacity * 100}
                onPreview={(value) => onPatch({ opacity: value / 100 })}
                onCommit={onDone}
            />
            <IconButton
                icon={paint.visible ? Eye : EyeOff}
                label={t(paint.visible ? 'interface.layers.hide' : 'interface.layers.show')}
                className="w-6"
                onClick={onToggle}
            />
            <IconButton icon={Minus} label={t('interface.remove')} className="w-6" onClick={onRemove} />
        </div>
    );
}

const Mixed = () => {
    const { t } = useTranslation();
    return <p className="text-xs text-[var(--text-muted)]">{t('interface.mixedList')}</p>;
};

const FillSection = observed(function FillSection() {
    const { t } = useTranslation();
    const { list, defaultFill } = useEngine(() => ({ list: useEditorPropertyList('fills'), ...useFillControls() }));
    return (
        <Section
            title={t('interface.fill')}
            actions={
                <IconButton icon={Plus} label={t('interface.add')} onClick={() => list.actions.add(defaultFill)} />
            }
        >
            <SharedStyle kind="fill" />
            {list.isMixed.value ? (
                <Mixed />
            ) : (
                list.items.value.map((paint, index) => (
                    // eslint-disable-next-line react/no-array-index-key -- paints have no other name
                    <div key={index} className="space-y-1">
                        <PaintRow
                            paint={paint}
                            onPatch={(changes) => list.actions.patch(index, changes)}
                            onDone={list.flush}
                            onToggle={() => list.actions.toggleVisibility(index)}
                            onRemove={() => list.actions.remove(index)}
                        />
                        {paint.type === 'SOLID' && (
                            <VariablePicker wide type="COLOR" paths={[`fills/${index}/color`]} />
                        )}
                    </div>
                ))
            )}
        </Section>
    );
});

const StrokeSection = observed(function StrokeSection() {
    const { t } = useTranslation();
    const { list, stroke } = useEngine(() => ({ list: useEditorPropertyList('strokes'), stroke: useStrokeControls() }));
    const items = list.items.value;
    const first = items[0];
    const node = list.activeNode.value;
    const patchAll = (changes: Partial<Stroke>) => items.forEach((_, index) => list.actions.patch(index, changes));
    const dash = first?.dashPattern ?? [];
    return (
        <Section
            title={t('interface.stroke.title')}
            actions={
                <IconButton
                    icon={Plus}
                    label={t('interface.add')}
                    onClick={() => list.actions.add(stroke.defaultStroke)}
                />
            }
        >
            <SharedStyle kind="stroke" />
            {list.isMixed.value ? (
                <Mixed />
            ) : (
                items.map((paint, index) => (
                    // eslint-disable-next-line react/no-array-index-key -- paints have no other name
                    <div key={index} className="space-y-1">
                        <PaintRow
                            paint={paint}
                            onPatch={(changes) => list.actions.patch(index, changes)}
                            onDone={list.flush}
                            onToggle={() => list.actions.toggleVisibility(index)}
                            onRemove={() => list.actions.remove(index)}
                        />
                        {paint.type === 'SOLID' && (
                            <VariablePicker wide type="COLOR" paths={[`strokes/${index}/color`]} />
                        )}
                    </div>
                ))
            )}
            {first && !list.isMixed.value && (
                <div className="flex gap-1.5">
                    <Choose
                        className="flex-1"
                        label={t('interface.stroke.align')}
                        value={stroke.currentAlign()}
                        options={(['INSIDE', 'CENTER', 'OUTSIDE'] as const).map(
                            (at) => [at, t(`interface.stroke.${at}`)] as const,
                        )}
                        onChange={stroke.updateAlign}
                    />
                    <NumberField
                        className="w-20 shrink-0"
                        label={t('interface.stroke.weight')}
                        mark="≡"
                        min={0}
                        value={first.weight}
                        onPreview={(weight) => patchAll({ weight })}
                        onCommit={list.flush}
                    />
                    <Popover onOpenChange={(open) => !open && list.flush()}>
                        <PopoverTrigger asChild>
                            <button
                                type="button"
                                aria-label={t('interface.stroke.more')}
                                title={t('interface.stroke.more')}
                                className="flex h-7 w-7 shrink-0 items-center justify-center rounded-md text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                            >
                                <Settings2 className="h-3.5 w-3.5" />
                            </button>
                        </PopoverTrigger>
                        <PopoverContent side="left" className="w-56 space-y-2 p-3">
                            <div className="grid grid-cols-2 gap-1.5">
                                <NumberField
                                    label={t('interface.stroke.dash')}
                                    mark="┄"
                                    min={0}
                                    value={dash[0] ?? 0}
                                    onPreview={(value) =>
                                        patchAll({ dashPattern: value > 0 ? [value, dash[1] ?? value] : [] })
                                    }
                                />
                                <NumberField
                                    label={t('interface.stroke.gap')}
                                    mark="↔"
                                    min={0}
                                    disabled={dash.length === 0}
                                    value={dash[1] ?? dash[0] ?? 0}
                                    onPreview={(value) => patchAll({ dashPattern: [dash[0] ?? value, value] })}
                                />
                            </div>
                            <Choose
                                label={t('interface.stroke.join')}
                                value={stroke.join.value}
                                options={(['MITER', 'BEVEL', 'ROUND'] as const).map(
                                    (kind) => [kind, t(`interface.stroke.joins.${kind}`)] as const,
                                )}
                                onChange={stroke.setJoin}
                            />
                            {(node?.type === 'LINE' || node?.type === 'VECTOR') && (
                                <Choose
                                    label={t('interface.stroke.cap')}
                                    value={stroke.cap.value}
                                    options={(
                                        ['NONE', 'ROUND', 'SQUARE', 'ARROW_LINES', 'ARROW_EQUILATERAL'] as const
                                    ).map((kind) => [kind, t(`interface.stroke.caps.${kind}`)] as const)}
                                    onChange={stroke.setCap}
                                />
                            )}
                            {(node?.type === 'FRAME' || node?.type === 'RECTANGLE') && (
                                <div className="grid grid-cols-2 gap-1.5">
                                    {(['top', 'right', 'bottom', 'left'] as const).map((side) => (
                                        <NumberField
                                            key={side}
                                            label={t(`interface.stroke.${side}`)}
                                            mark={{ top: '↑', right: '→', bottom: '↓', left: '←' }[side]}
                                            min={0}
                                            value={stroke.borderWeight(side)}
                                            onPreview={(value) => stroke.updateBorderWeight(side, value)}
                                            onCommit={stroke.commitBorderWeight}
                                            onCancel={stroke.cancelBorderWeight}
                                        />
                                    ))}
                                </div>
                            )}
                        </PopoverContent>
                    </Popover>
                </div>
            )}
        </Section>
    );
});

const EFFECTS = ['DROP_SHADOW', 'INNER_SHADOW', 'LAYER_BLUR', 'BACKGROUND_BLUR', 'NOISE', 'TEXTURE', 'GLASS'] as const;

const EffectsSection = observed(function EffectsSection() {
    const { t } = useTranslation();
    const { list, effects } = useEngine(() => ({
        list: useEditorPropertyList('effects'),
        effects: useEffectsControls(),
    }));
    const node = list.activeNode.value;
    const patch: typeof list.actions.patch = (index, changes) => list.actions.patch(index, changes);
    const number = (index: number, value: number, change: (value: number) => Partial<Effect>) => ({
        value,
        onPreview: (next: number) => effects.scrubEffect(index, change(next)),
        onCommit: (next: number) => effects.commitEffect(index, change(next)),
        onCancel: effects.cancelEffect,
    });
    return (
        <Section
            title={t('interface.effect.title')}
            actions={
                <IconButton
                    icon={Plus}
                    label={t('interface.add')}
                    onClick={() => list.actions.add(effects.createDefaultEffect())}
                />
            }
        >
            <SharedStyle kind="effect" />
            {list.isMixed.value ? (
                <Mixed />
            ) : (
                list.items.value.map((effect, index) => (
                    // eslint-disable-next-line react/no-array-index-key -- effects have no other name
                    <div key={index} className={cn('flex items-center gap-1', !effect.visible && 'opacity-50')}>
                        <Popover>
                            <PopoverTrigger asChild>
                                <button
                                    type="button"
                                    aria-label={t('interface.effect.settings')}
                                    title={t('interface.effect.settings')}
                                    className="flex h-7 w-7 shrink-0 items-center justify-center rounded-md border border-[var(--border-default)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                                >
                                    <Settings2 className="h-3.5 w-3.5" />
                                </button>
                            </PopoverTrigger>
                            <PopoverContent side="left" align="start" className="w-56 space-y-2 p-3">
                                {effects.isShadow(effect.type) && (
                                    <div className="grid grid-cols-2 gap-1.5">
                                        <NumberField
                                            label={t('interface.position.x')}
                                            mark="X"
                                            {...number(index, effect.offset.x, (x) => ({
                                                offset: { ...effect.offset, x },
                                            }))}
                                        />
                                        <NumberField
                                            label={t('interface.position.y')}
                                            mark="Y"
                                            {...number(index, effect.offset.y, (y) => ({
                                                offset: { ...effect.offset, y },
                                            }))}
                                        />
                                    </div>
                                )}
                                {(effects.isShadow(effect.type) || effects.isBlur(effect.type) || effect.glass) && (
                                    <NumberField
                                        label={t('interface.effect.blur')}
                                        mark="◌"
                                        min={0}
                                        {...number(index, effect.radius, (radius) => ({ radius }))}
                                    />
                                )}
                                {effects.isShadow(effect.type) && (
                                    <NumberField
                                        label={t('interface.effect.spread')}
                                        mark="↔"
                                        disabled={effects.spreadBlocker.value !== null}
                                        {...number(index, effect.spread, (spread) => ({ spread }))}
                                    />
                                )}
                                {(effects.isShadow(effect.type) || effect.type === 'NOISE') && (
                                    <div className="flex items-center justify-between text-xs text-[var(--text-secondary)]">
                                        {t('interface.effect.color')}
                                        <PaintSwatch
                                            solidOnly
                                            label={t('interface.effect.color')}
                                            paint={{
                                                type: 'SOLID',
                                                color: { ...effect.color, a: 1 },
                                                opacity: effect.color.a,
                                                visible: true,
                                            }}
                                            onChange={({ color, opacity }) =>
                                                effects.updateColor(patch, index, {
                                                    ...(color ?? effect.color),
                                                    a: opacity ?? effect.color.a,
                                                })
                                            }
                                            onDone={list.flush}
                                        />
                                    </div>
                                )}
                                {effect.glass &&
                                    (
                                        ['refraction', 'depth', 'dispersion', 'lightIntensity', 'lightAngle'] as const
                                    ).map((key) => {
                                        const glass = effect.glass!;
                                        const rate = key === 'depth' || key === 'lightAngle' ? 1 : 100;
                                        return (
                                            <label
                                                key={key}
                                                className="flex items-center justify-between gap-2 text-xs text-[var(--text-secondary)]"
                                            >
                                                {t(`interface.effect.${key}`)}
                                                <NumberField
                                                    className="w-20"
                                                    label={t(`interface.effect.${key}`)}
                                                    mark="·"
                                                    {...number(index, glass[key] * rate, (value) => ({
                                                        glass: { ...glass, [key]: value / rate },
                                                    }))}
                                                />
                                            </label>
                                        );
                                    })}
                            </PopoverContent>
                        </Popover>
                        <Choose
                            className="flex-1"
                            label={t('interface.effect.kind')}
                            value={
                                (EFFECTS as readonly string[]).includes(effect.type) ? (effect.type as 'NOISE') : null
                            }
                            options={EFFECTS.map((kind) => [kind, t(`interface.effect.kinds.${kind}`)] as const)}
                            onChange={(kind) => effects.updateType(patch, node, index, kind)}
                        />
                        <IconButton
                            icon={effect.visible ? Eye : EyeOff}
                            label={t(effect.visible ? 'interface.layers.hide' : 'interface.layers.show')}
                            className="w-6"
                            onClick={() => list.actions.toggleVisibility(index)}
                        />
                        <IconButton
                            icon={Minus}
                            label={t('interface.remove')}
                            className="w-6"
                            onClick={() => list.actions.remove(index)}
                        />
                    </div>
                ))
            )}
        </Section>
    );
});

const ComponentSection = observed(function ComponentSection() {
    const { t } = useTranslation();
    const { active, controls, setValue, setTextValue, flush } = useEngine(() => useComponentProperties());
    if (!active.value) return null;
    return (
        <Section title={t('interface.component')}>
            {controls.value.map(({ id, name, type, value, options }) => (
                <div key={id} className="grid grid-cols-[1fr_1.4fr] items-center gap-2">
                    <span className="truncate text-xs text-[var(--text-secondary)]" title={name}>
                        {name}
                    </span>
                    {type === 'BOOLEAN' ? (
                        <Switch
                            aria-label={name}
                            checked={value === 'true'}
                            onCheckedChange={(on) => setValue(id, String(on))}
                        />
                    ) : type === 'TEXT' ? (
                        <TextField
                            label={name}
                            value={value === MIXED ? '' : value}
                            placeholder={value === MIXED ? t('interface.mixed') : undefined}
                            onCommit={(text) => {
                                setTextValue(id, text);
                                flush();
                            }}
                        />
                    ) : (
                        <Choose
                            label={name}
                            value={value}
                            options={options.map((option) => [option.value, option.label] as const)}
                            onChange={(next) => setValue(id, next)}
                        />
                    )}
                </div>
            ))}
        </Section>
    );
});

const SelectionColors = observed(function SelectionColors() {
    const { t } = useTranslation();
    const { colors, shown, replace, begin, finish } = useEngine(useSelectionColors);
    if (!shown.value) return null;
    return (
        <Section title={t('interface.selectionColors')}>
            {colors.value.slice(0, 30).map(({ color, opacity }, index) => (
                // eslint-disable-next-line react/no-array-index-key -- a color changes while its row stays
                <div key={index} className="flex items-center gap-2 text-xs" onPointerDownCapture={begin}>
                    <PaintSwatch
                        solidOnly
                        label={`#${toHex(color)}`}
                        paint={{ type: 'SOLID', color, opacity, visible: true }}
                        onChange={(changes) =>
                            replace(index, { color: changes.color ?? color, opacity: changes.opacity ?? opacity })
                        }
                        onDone={finish}
                    />
                    <span className="flex-1 font-mono">{toHex(color)}</span>
                    <span className="text-[var(--text-muted)] tabular-nums">{Math.round(opacity * 100)}%</span>
                </div>
            ))}
        </Section>
    );
});

const AUTO = 'auto';
const NO_STATUS = 'none';

/** The mode of each variable collection the selection, or the page, shows. */
const ModesSection = observed(function ModesSection() {
    const { t } = useTranslation();
    const { choices, setMode } = useEngine(useVariableModes);
    if (choices.value.length === 0) return null;
    return (
        <Section title={t('interface.modes.title')}>
            {choices.value.map(({ collectionId, label, modes, value, inherited }) => (
                <div key={collectionId} className="grid grid-cols-[1fr_1.4fr] items-center gap-2">
                    <span className="truncate text-xs text-[var(--text-secondary)]">{label}</span>
                    <Choose
                        label={label}
                        value={value === MIXED ? MIXED : (value ?? AUTO)}
                        options={[
                            [
                                AUTO,
                                inherited
                                    ? t('interface.modes.autoNow', { mode: inherited.name })
                                    : t('interface.modes.auto'),
                            ],
                            ...modes.map(({ modeId, name }) => [modeId, name] as const),
                        ]}
                        onChange={(mode) => setMode(collectionId, mode === AUTO ? null : mode)}
                    />
                </div>
            ))}
        </Section>
    );
});

const PageSection = observed(function PageSection() {
    const { t } = useTranslation();
    const { editor, state } = useSession();
    const color = state.pageColor;
    return (
        <Section title={t('interface.page')}>
            <div className="flex items-center gap-2">
                <PaintSwatch
                    solidOnly
                    label={t('interface.pageColor')}
                    paint={{ type: 'SOLID', color: { ...color, a: 1 }, opacity: color.a, visible: true }}
                    onChange={(changes) =>
                        editor.setPageColor({ ...(changes.color ?? color), a: changes.opacity ?? color.a })
                    }
                />
                <TextField
                    label={t('interface.paint.hex')}
                    value={toHex(color)}
                    className="font-mono"
                    onCommit={(text) => {
                        const next = fromHex(text, color.a);
                        if (next) editor.setPageColor(next);
                    }}
                />
            </div>
        </Section>
    );
});

/** Every setting of the selection; the page's own when nothing is selected. */
export const PropertiesPanel = observed(function PropertiesPanel({ title }: { title: string }) {
    const { editor, state } = useSession();
    void state.sceneVersion;
    const nodes = [...state.selectedIds].flatMap((id) => editor.graph.getNode(id) ?? []);
    if (nodes.length === 0)
        return (
            <>
                <PageSection />
                <ModesSection />
                <ExportSection title={title} />
            </>
        );
    const texts = nodes.every((node) => node.type === 'TEXT');
    // Settings half typed belong to the layer they were typed for.
    const key = [...state.selectedIds].join();
    return (
        <div key={key}>
            <StatusSection />
            <PositionSection />
            <ComponentSection />
            <LayoutSection />
            <AppearanceSection />
            {texts && <TextSection />}
            <FillSection />
            <StrokeSection />
            <EffectsSection />
            <GuidesSection />
            <ModesSection />
            <SelectionColors />
            <ExportSection title={title} />
        </div>
    );
});
