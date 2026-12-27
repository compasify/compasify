import { BUILTIN_IO_FORMATS, IORegistry } from '@open-pencil/core/io';
import { useExport } from '@open-pencil/vue/document/export';
import { Download, Minus, Plus } from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';
import { download, fileName } from '@/lib/whiteboard/export';
import { observed, useEngine, useInterfaceEditor } from './engine';
import { Choose, IconButton, Section } from './fields';

const io = new IORegistry(BUILTIN_IO_FORMATS);
const FORMATS = ['png', 'jpg', 'webp', 'svg', 'pdf'] as const;

/** The files the selection, or the whole page, is taken out as. */
export const ExportSection = observed(function ExportSection({ title }: { title: string }) {
    const { t } = useTranslation();
    const editor = useInterfaceEditor();
    const output = useEngine(useExport);
    const [working, setWorking] = useState(false);
    const settings = output.activeSettings.value;

    const run = async () => {
        setWorking(true);
        try {
            const target =
                output.activeTarget.value === 'page'
                    ? { scope: 'page' as const, pageId: editor.state.currentPageId }
                    : { scope: 'selection' as const, nodeIds: output.targetIds.value };
            for (const { format, scale } of settings) {
                const result = await io.exportContent(
                    format,
                    { graph: editor.graph, target },
                    output.formatSupportsScale(format) ? { scale } : undefined,
                    { canvasKit: editor.renderer?.ck, renderer: editor.renderer ?? undefined },
                );
                const data = typeof result.data === 'string' ? result.data : new Uint8Array(result.data);
                const name = target.scope === 'page' ? title : output.activeName.value;
                const suffix = scale === 1 || !output.formatSupportsScale(format) ? '' : `@${scale}x`;
                download(new Blob([data], { type: result.mimeType }), fileName(`${name}${suffix}`, result.extension));
            }
        } catch (reason) {
            console.error(reason);
            toast.error(t('interface.export.failed'));
        } finally {
            setWorking(false);
        }
    };

    return (
        <Section
            title={t('interface.export.title')}
            actions={<IconButton icon={Plus} label={t('interface.add')} onClick={output.addSetting} />}
        >
            {settings.map((setting, index) => (
                // eslint-disable-next-line react/no-array-index-key -- settings have no other name
                <div key={index} className="flex items-center gap-1">
                    <Choose
                        className="w-20 shrink-0"
                        label={t('interface.export.scale')}
                        value={String(setting.scale)}
                        options={output.scales.map((scale) => [String(scale), `${scale}x`] as const)}
                        onChange={(scale) => output.updateScale(index, Number(scale))}
                    />
                    <Choose
                        className="flex-1"
                        label={t('interface.export.format')}
                        value={setting.format as (typeof FORMATS)[number]}
                        options={FORMATS.map((format) => [format, format.toUpperCase()] as const)}
                        onChange={(format) => output.updateFormat(index, format)}
                    />
                    <IconButton
                        icon={Minus}
                        label={t('interface.remove')}
                        onClick={() => output.removeSetting(index)}
                    />
                </div>
            ))}
            {settings.length > 0 && (
                <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    className="w-full"
                    disabled={working}
                    onClick={() => void run()}
                >
                    <Download className="h-3.5 w-3.5" />
                    <span className="truncate">{t('interface.export.run', { name: output.activeName.value })}</span>
                </Button>
            )}
        </Section>
    );
});
