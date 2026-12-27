import type { LayoutGrid } from '@open-pencil/scene-graph';
import { AUTO_LAYOUT_GRID_COUNT, layoutGridCount } from '@open-pencil/scene-graph/layout';
import { Eye, EyeOff, Minus, Plus } from 'lucide-react';
import { useTranslation } from '@/i18n';
import { observed, useSession } from './engine';
import { Choose, IconButton, NumberField, Section } from './fields';
import { PaintSwatch } from './PaintField';
import { SharedStyle } from './SharedStyle';

const FRAMES = ['FRAME', 'COMPONENT', 'COMPONENT_SET', 'INSTANCE'];
const PATTERNS = ['GRID', 'COLUMNS', 'ROWS'] as const;
const NEW_GUIDE: LayoutGrid = {
    visible: true,
    color: { r: 0.15, g: 0.39, b: 0.92, a: 0.1 },
    pattern: 'COLUMNS',
    axis: 'X',
    type: 'STRETCH',
    alignment: 'STRETCH',
    count: 12,
    gutterSize: 24,
    offset: 24,
    sectionSize: 8,
};

const patternOf = ({ pattern, axis }: LayoutGrid): (typeof PATTERNS)[number] =>
    pattern === 'STRIPES' ? (axis === 'Y' ? 'ROWS' : 'COLUMNS') : (pattern ?? 'GRID');

/** The columns, rows and grids that help to line things up in a frame. They are never exported. */
export const GuidesSection = observed(function GuidesSection() {
    const { t } = useTranslation();
    const { editor, state } = useSession();
    void state.sceneVersion;
    const nodes = [...state.selectedIds].flatMap((id) => editor.graph.getNode(id) ?? []);
    if (nodes.length === 0 || !nodes.every(({ type }) => FRAMES.includes(type))) return null;
    const guides = nodes[0]?.layoutGrids ?? [];
    const isMixed = nodes.some(({ layoutGrids }) => JSON.stringify(layoutGrids) !== JSON.stringify(guides));
    const put = (next: LayoutGrid[]) =>
        editor.undo.runBatch('Change layout guides', () =>
            nodes.forEach(({ id }) =>
                editor.updateNodeWithUndo(id, { layoutGrids: structuredClone(next) }, 'Change layout guides'),
            ),
        );
    return (
        <Section
            title={t('interface.guides.title')}
            actions={
                <IconButton
                    icon={Plus}
                    label={t('interface.add')}
                    onClick={() => put([...(isMixed ? [] : guides), NEW_GUIDE])}
                />
            }
        >
            {(guides.length > 0 || isMixed) && <SharedStyle kind="grid" />}
            {isMixed ? (
                <p className="text-xs text-[var(--text-muted)]">{t('interface.mixedList')}</p>
            ) : (
                guides.map((guide, index) => {
                    const pattern = patternOf(guide);
                    const color = guide.color ?? NEW_GUIDE.color!;
                    const align = guide.alignment ?? guide.type ?? 'STRETCH';
                    const count = layoutGridCount(guide);
                    const patch = (changes: Partial<LayoutGrid>) =>
                        put(guides.map((item, at) => (at === index ? { ...item, ...changes } : item)));
                    const number = (key: 'gutterSize' | 'sectionSize' | 'offset') => ({
                        label: t(`interface.guides.${key}`),
                        value: guide[key] ?? 0,
                        min: key === 'sectionSize' ? 1 : 0,
                        onPreview: () => undefined,
                        onCommit: (value: number) => patch({ [key]: value }),
                    });
                    return (
                        // eslint-disable-next-line react/no-array-index-key -- guides have no other name
                        <div key={index} className="space-y-1.5">
                            <div className="flex items-center gap-1">
                                <PaintSwatch
                                    solidOnly
                                    label={t('interface.guides.color')}
                                    paint={{
                                        type: 'SOLID',
                                        color: { ...color, a: 1 },
                                        opacity: color.a,
                                        visible: true,
                                    }}
                                    onChange={(changes) =>
                                        patch({
                                            color: { ...(changes.color ?? color), a: changes.opacity ?? color.a },
                                        })
                                    }
                                />
                                <Choose
                                    className="flex-1"
                                    label={t('interface.guides.title')}
                                    value={pattern}
                                    options={PATTERNS.map(
                                        (kind) => [kind, t(`interface.guides.kinds.${kind}`)] as const,
                                    )}
                                    onChange={(kind) =>
                                        patch({
                                            pattern: kind,
                                            axis: kind === 'ROWS' ? 'Y' : 'X',
                                            sectionSize: guide.sectionSize || 8,
                                        })
                                    }
                                />
                                <IconButton
                                    icon={guide.visible === false ? EyeOff : Eye}
                                    label={t(
                                        guide.visible === false ? 'interface.layers.show' : 'interface.layers.hide',
                                    )}
                                    onClick={() => patch({ visible: guide.visible === false })}
                                />
                                <IconButton
                                    icon={Minus}
                                    label={t('interface.remove')}
                                    onClick={() => put(guides.filter((_, at) => at !== index))}
                                />
                            </div>
                            <div className="grid grid-cols-2 gap-1.5">
                                {pattern === 'GRID' ? (
                                    <NumberField mark="#" {...number('sectionSize')} />
                                ) : (
                                    <>
                                        <NumberField
                                            label={t('interface.guides.count')}
                                            mark="#"
                                            min={1}
                                            max={200}
                                            value={count === AUTO_LAYOUT_GRID_COUNT ? 1 : count}
                                            onPreview={() => undefined}
                                            onCommit={(value) => patch({ count: Math.round(value) })}
                                        />
                                        <Choose
                                            label={t('interface.guides.align')}
                                            value={align}
                                            options={(['STRETCH', 'MIN', 'CENTER', 'MAX'] as const).map(
                                                (at) => [at, t(`interface.guides.at.${at}`)] as const,
                                            )}
                                            onChange={(alignment) => patch({ alignment, type: alignment })}
                                        />
                                        <NumberField mark="↔" {...number('gutterSize')} />
                                        {align !== 'CENTER' && <NumberField mark="⇥" {...number('offset')} />}
                                        {align !== 'STRETCH' && <NumberField mark="W" {...number('sectionSize')} />}
                                    </>
                                )}
                            </div>
                        </div>
                    );
                })
            )}
        </Section>
    );
});
