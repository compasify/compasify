import { linkFromInput } from '@open-pencil/core/text';
import { MIXED } from '@open-pencil/vue/controls/node-props';
import {
    featureEnabled,
    type NumberPosition,
    numberPositionChanges,
    numberPositionOf,
    type NumberStyle,
    numberStyleChanges,
    numberStyleOf,
    type useTypography,
} from '@open-pencil/vue/controls/typography';
import { Settings2, Unlink } from 'lucide-react';
import type { ReactNode } from 'react';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Switch } from '@/components/ui/switch';
import { type TranslationKey, useTranslation } from '@/i18n';
import { en } from '@/i18n/en';
import { observed, useSession } from './engine';
import { Choose, IconButton, NumberField, TextField } from './fields';

type Typography = ReturnType<typeof useTypography>;

const Row = ({ label, children }: { label: string; children: ReactNode }) => (
    <div className="grid min-h-7 grid-cols-[1fr_7rem] items-center gap-2 text-xs text-[var(--text-secondary)]">
        <span className="truncate" title={label}>
            {label}
        </span>
        <span className="flex justify-end">{children}</span>
    </div>
);

/** The link of the selected characters, or of the whole text. */
export const TextLink = observed(function TextLink({ nodeId }: { nodeId: string }) {
    const { t } = useTranslation();
    const { editor, state } = useSession();
    void state.sceneVersion;
    void state.textSelectionVersion;
    const link = editor.getTextLink(nodeId);
    const shown = link?.type === 'NODE' ? (editor.graph.getNode(link.value)?.name ?? '') : (link?.value ?? '');
    return (
        <div className="flex items-center gap-1">
            <TextField
                key={`${nodeId}${shown}`}
                label={t('interface.text.link')}
                placeholder={t('interface.text.link')}
                value={shown}
                onCommit={(typed) => editor.setTextLink(nodeId, linkFromInput(typed.trim()) ?? null)}
            />
            {link && (
                <IconButton
                    icon={Unlink}
                    label={t('interface.text.unlink')}
                    onClick={() => editor.setTextLink(nodeId, null)}
                />
            )}
        </div>
    );
});

/** The finer settings of text: paragraphs, underline, and what its font itself offers. */
export const TextDetails = observed(function TextDetails({ text }: { text: Typography }) {
    const { t } = useTranslation();
    void useSession().state.sceneVersion;
    const node = text.nodes.value[0];
    if (!node) return null;
    const axes = text.axes.value;
    const offered = text.fontFeatures.value;
    const nameOf = ({ tag, name }: { tag: string; name: string | null }) =>
        tag in en.interface.text.features ? t(`interface.text.features.${tag}` as TranslationKey) : (name ?? tag);
    const features = offered && [
        ...offered.letterCase,
        ...offered.numbers,
        ...offered.letterforms,
        ...offered.stylisticSets,
        ...offered.characterVariants,
        ...offered.other,
    ];
    return (
        <Popover>
            <PopoverTrigger asChild>
                <button
                    type="button"
                    aria-label={t('interface.text.details')}
                    title={t('interface.text.details')}
                    className="flex h-7 w-7 shrink-0 items-center justify-center rounded-md text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                >
                    <Settings2 className="h-3.5 w-3.5" />
                </button>
            </PopoverTrigger>
            <PopoverContent
                side="left"
                align="start"
                className="max-h-[70vh] w-72 space-y-1 overflow-y-auto p-3 scrollbar-thin"
            >
                {(['paragraphSpacing', 'paragraphIndent'] as const).map((field) => (
                    <Row key={field} label={t(`interface.text.${field}`)}>
                        <NumberField
                            label={t(`interface.text.${field}`)}
                            mark={field === 'paragraphSpacing' ? '↕' : '⇥'}
                            min={0}
                            value={text.paragraphSpacing(field)}
                            onPreview={(value) => text.previewParagraphSpacing(field, value)}
                            onCommit={(value) => text.setParagraphSpacing(field, value)}
                            onCancel={text.cancelParagraphSpacing}
                        />
                    </Row>
                ))}
                <Row label={t('interface.text.truncate')}>
                    <Switch
                        aria-label={t('interface.text.truncate')}
                        checked={text.merged('textTruncation') === 'ENDING'}
                        onCheckedChange={(on) => text.setTruncation(on ? 'ENDING' : 'DISABLED')}
                    />
                </Row>
                <Row label={t('interface.text.trim')}>
                    <Switch
                        aria-label={t('interface.text.trim')}
                        checked={text.merged('leadingTrim') === 'CAP_HEIGHT'}
                        onCheckedChange={(on) => text.setLeadingTrim(on ? 'CAP_HEIGHT' : 'NONE')}
                    />
                </Row>
                {text.activeFormatting.value.includes('underline') && (
                    <Row label={t('interface.text.underlineStyle')}>
                        <Choose
                            className="w-full"
                            label={t('interface.text.underlineStyle')}
                            value={text.merged('textDecorationStyle')}
                            options={(['SOLID', 'DOTTED', 'WAVY'] as const).map(
                                (kind) => [kind, t(`interface.text.underlines.${kind}`)] as const,
                            )}
                            onChange={text.setDecorationStyle}
                        />
                    </Row>
                )}
                {axes.length > 0 && (
                    <h4 className="pt-2 text-xs font-semibold text-[var(--text-primary)]">
                        {t('interface.text.axes')}
                    </h4>
                )}
                {axes.map((axis) => {
                    const name =
                        axis.tag in en.interface.text.axis
                            ? t(`interface.text.axis.${axis.tag}` as TranslationKey)
                            : axis.name;
                    return (
                        <Row key={axis.tag} label={name}>
                            <NumberField
                                label={name}
                                mark="↔"
                                min={axis.min}
                                max={axis.max}
                                value={axis.value}
                                onPreview={(value) => text.previewAxis(axis.tag, value)}
                                onCommit={(value) => text.setAxis(axis.tag, value)}
                                onCancel={text.cancelAxis}
                            />
                        </Row>
                    );
                })}
                {offered && (
                    <>
                        <h4 className="pt-2 text-xs font-semibold text-[var(--text-primary)]">
                            {t('interface.text.fontOptions')}
                        </h4>
                        {offered.numberStyles.length > 0 && (
                            <Row label={t('interface.text.numberStyle')}>
                                <Choose<NumberStyle>
                                    className="w-full"
                                    label={t('interface.text.numberStyle')}
                                    value={numberStyleOf(node.fontFeatures)}
                                    options={offered.numberStyles.map(
                                        (kind) => [kind, t(`interface.text.numberStyles.${kind}`)] as const,
                                    )}
                                    onChange={(kind) =>
                                        text.setFontFeatures('Change number style', numberStyleChanges(kind))
                                    }
                                />
                            </Row>
                        )}
                        {offered.numberPositions.length > 0 && (
                            <Row label={t('interface.text.numberPosition')}>
                                <Choose<NumberPosition>
                                    className="w-full"
                                    label={t('interface.text.numberPosition')}
                                    value={numberPositionOf(node.fontFeatures)}
                                    options={offered.numberPositions.map(
                                        (kind) => [kind, t(`interface.text.numberPositions.${kind}`)] as const,
                                    )}
                                    onChange={(kind) =>
                                        text.setFontFeatures('Change number position', numberPositionChanges(kind))
                                    }
                                />
                            </Row>
                        )}
                        {[
                            { tag: 'LIGA', name: null },
                            { tag: 'CALT', name: null },
                            { tag: 'KERN', name: null },
                            ...(features ?? []),
                        ].map((feature) => (
                            <Row key={feature.tag} label={nameOf(feature)}>
                                <Switch
                                    aria-label={nameOf(feature)}
                                    checked={featureEnabled(node.fontFeatures, feature.tag)}
                                    onCheckedChange={(on) => text.setFontFeature(feature.tag, on)}
                                />
                            </Row>
                        ))}
                    </>
                )}
                {text.fontFamily.value === '' || text.merged('fontFamily') === MIXED ? (
                    <p className="text-xs text-[var(--text-muted)]">{t('interface.text.oneFont')}</p>
                ) : null}
            </PopoverContent>
        </Popover>
    );
});
