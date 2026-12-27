import { fontManager } from '@open-pencil/core/text';
import type { TextCase } from '@open-pencil/scene-graph';
import { lineHeightPixels, pixelLength, textLengthPixels } from '@open-pencil/scene-graph/text';
import { MIXED } from '@open-pencil/vue/controls/node-props';
import { useTypography } from '@open-pencil/vue/controls/typography';
import {
    AlignCenter,
    AlignJustify,
    AlignLeft,
    AlignRight,
    AlignVerticalJustifyCenter,
    AlignVerticalJustifyEnd,
    AlignVerticalJustifyStart,
    ChevronsUpDown,
    Italic,
    List,
    ListOrdered,
    Strikethrough,
    Underline,
} from 'lucide-react';
import { useEffect, useState } from 'react';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';
import { observed, useEngine, useInterfaceEditor } from './engine';
import { SharedStyle } from './SharedStyle';
import { TextDetails, TextLink } from './TextDetails';
import { Choose, IconButton, IconChoice, NumberField, Section } from './fields';

function FontPicker({ value, onPick }: { value: string; onPick: (family: string) => void }) {
    const { t } = useTranslation();
    const [open, setOpen] = useState(false);
    const [query, setQuery] = useState('');
    const [families, setFamilies] = useState<string[]>([]);
    useEffect(() => {
        if (open) void fontManager.listFamilies().then(setFamilies);
    }, [open]);
    const shown = families.filter((family) => family.toLowerCase().includes(query.trim().toLowerCase()));
    return (
        <Popover open={open} onOpenChange={setOpen}>
            <PopoverTrigger asChild>
                <button
                    type="button"
                    aria-label={t('interface.text.family')}
                    className="flex h-7 w-full items-center gap-1 rounded-md border border-[var(--border-default)] bg-[var(--bg-canvas)] px-2 text-xs"
                >
                    <span className="min-w-0 flex-1 truncate text-left">{value}</span>
                    <ChevronsUpDown className="h-3 w-3 shrink-0 text-[var(--text-muted)]" />
                </button>
            </PopoverTrigger>
            <PopoverContent side="left" align="start" className="w-60 p-1.5">
                <input
                    autoFocus
                    className="mb-1 h-8 w-full rounded-md bg-[var(--bg-subtle)] px-2 text-xs outline-none"
                    placeholder={t('interface.text.search')}
                    aria-label={t('interface.text.search')}
                    value={query}
                    onChange={(event) => setQuery(event.target.value)}
                />
                <div role="listbox" className="max-h-72 overflow-y-auto scrollbar-thin">
                    {shown.map((family) => (
                        <button
                            key={family}
                            type="button"
                            role="option"
                            aria-selected={family === value}
                            className={cn(
                                'block w-full truncate rounded px-2 py-1.5 text-left text-xs hover:bg-[var(--bg-hover)]',
                                family === value && 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]',
                            )}
                            onClick={() => {
                                onPick(family);
                                setOpen(false);
                            }}
                        >
                            {family}
                        </button>
                    ))}
                    {shown.length === 0 && (
                        <p className="p-2 text-xs text-[var(--text-muted)]">{t('interface.text.noFont')}</p>
                    )}
                </div>
            </PopoverContent>
        </Popover>
    );
}

const CASES = ['ORIGINAL', 'UPPER', 'LOWER', 'TITLE', 'SMALL_CAPS'] as const satisfies readonly TextCase[];

export const TextSection = observed(function TextSection() {
    const { t } = useTranslation();
    const editor = useInterfaceEditor();
    const text = useEngine(() =>
        useTypography({ fontLoader: { load: (family, style) => fontManager.loadFont(family, style) } }),
    );
    void editor.state.sceneVersion;
    const node = text.nodes.value[0];
    if (!node) return null;
    const formats = text.activeFormatting.value;
    const missing = text.missingFonts.value;
    const face = text.faceName.value;
    const lineHeight = text.merged('lineHeight');
    const letterSpacing = text.merged('letterSpacing');
    return (
        <Section title={t('interface.text.title')} actions={<TextDetails text={text} />}>
            {missing.length > 0 && (
                <p className="rounded-md bg-[var(--warning-bg)] px-2 py-1.5 text-xs text-[var(--warning-fg)]">
                    {t('interface.text.missing', { fonts: missing.join(', ') })}
                </p>
            )}
            <SharedStyle kind="text" />
            <FontPicker value={text.fontFamily.value} onPick={(family) => void text.setFamily(family)} />
            <div className="grid grid-cols-[1.4fr_1fr] gap-1.5">
                <Choose
                    label={t('interface.text.style')}
                    value={face}
                    options={text.faces.value.map(({ value, label }) => [value, label] as const)}
                    onChange={(style) => void text.setFace(style)}
                />
                <NumberField
                    label={t('interface.text.size')}
                    mark="T"
                    min={1}
                    value={text.merged('fontSize')}
                    follows={['fontSize']}
                    onPreview={(value) => text.updateProp('fontSize', value)}
                    onCommit={(value, previous) => text.commitProp('fontSize', value, previous)}
                    onCancel={() => text.cancelProp('fontSize')}
                />
                <NumberField
                    label={t('interface.text.lineHeight')}
                    mark="↕"
                    min={0}
                    follows={['lineHeight']}
                    value={
                        lineHeight === MIXED
                            ? MIXED
                            : (lineHeightPixels(lineHeight, node.fontSize) ?? Math.round(node.fontSize * 1.2))
                    }
                    onPreview={(value) => text.updateProp('lineHeight', pixelLength(value))}
                    onCommit={(value, previous) =>
                        text.commitProp('lineHeight', pixelLength(value), pixelLength(previous))
                    }
                    onCancel={() => text.cancelProp('lineHeight')}
                />
                <NumberField
                    label={t('interface.text.letterSpacing')}
                    mark="↔"
                    step={0.1}
                    follows={['letterSpacing']}
                    value={letterSpacing === MIXED ? MIXED : textLengthPixels(letterSpacing, node.fontSize)}
                    onPreview={(value) => text.updateProp('letterSpacing', pixelLength(value))}
                    onCommit={(value, previous) =>
                        text.commitProp('letterSpacing', pixelLength(value), pixelLength(previous))
                    }
                    onCancel={() => text.cancelProp('letterSpacing')}
                />
            </div>
            <div className="grid grid-cols-2 gap-1.5">
                <IconChoice
                    label={t('interface.text.align')}
                    value={text.merged('textAlignHorizontal')}
                    options={[
                        ['LEFT', AlignLeft, t('interface.text.left')],
                        ['CENTER', AlignCenter, t('interface.text.center')],
                        ['RIGHT', AlignRight, t('interface.text.right')],
                        ['JUSTIFIED', AlignJustify, t('interface.text.justify')],
                    ]}
                    onChange={text.setAlign}
                />
                <IconChoice
                    label={t('interface.text.verticalAlign')}
                    value={text.merged('textAlignVertical')}
                    options={[
                        ['TOP', AlignVerticalJustifyStart, t('interface.position.align.top')],
                        ['CENTER', AlignVerticalJustifyCenter, t('interface.position.align.middle')],
                        ['BOTTOM', AlignVerticalJustifyEnd, t('interface.position.align.bottom')],
                    ]}
                    onChange={text.setVerticalAlign}
                />
            </div>
            <div className="flex">
                <IconButton
                    icon={Italic}
                    label={t('interface.text.italic')}
                    active={formats.includes('italic')}
                    onClick={text.toggleItalic}
                />
                <IconButton
                    icon={Underline}
                    label={t('interface.text.underline')}
                    active={formats.includes('underline')}
                    onClick={() => text.toggleDecoration('UNDERLINE')}
                />
                <IconButton
                    icon={Strikethrough}
                    label={t('interface.text.strikethrough')}
                    active={formats.includes('strikethrough')}
                    onClick={() => text.toggleDecoration('STRIKETHROUGH')}
                />
                <span className="flex-1" />
                {(
                    [
                        ['UNORDERED', List],
                        ['ORDERED', ListOrdered],
                    ] as const
                ).map(([kind, icon]) => (
                    <IconButton
                        key={kind}
                        icon={icon}
                        label={t(`interface.text.list.${kind}`)}
                        active={text.listType.value === kind}
                        onClick={() => text.setListType(text.listType.value === kind ? 'NONE' : kind)}
                    />
                ))}
            </div>
            <div className="grid grid-cols-2 gap-1.5">
                <Choose
                    label={t('interface.text.case')}
                    value={text.merged('textCase') as (typeof CASES)[number]}
                    options={CASES.map((kind) => [kind, t(`interface.text.cases.${kind}`)] as const)}
                    onChange={text.setTextCase}
                />
                <Choose
                    label={t('interface.text.resize')}
                    value={text.merged('textAutoResize')}
                    options={(['WIDTH_AND_HEIGHT', 'HEIGHT', 'NONE'] as const).map(
                        (kind) => [kind, t(`interface.text.resizing.${kind}`)] as const,
                    )}
                    onChange={(textAutoResize) =>
                        editor.undo.runBatch('Change text resizing', () =>
                            text.nodes.value.forEach(({ id }) => editor.updateNodeWithUndo(id, { textAutoResize })),
                        )
                    }
                />
            </div>
            {text.nodes.value.length === 1 && <TextLink nodeId={node.id} />}
        </Section>
    );
});
