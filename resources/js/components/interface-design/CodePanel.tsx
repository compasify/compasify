import { layerCode } from '@open-pencil/core/io';
import { Copy } from 'lucide-react';
import { useEffect, useState } from 'react';
import { toast } from 'sonner';
import { useTranslation } from '@/i18n';
import { observed, useSession } from './engine';
import { Choose, IconButton } from './fields';

const FRAMEWORKS = [
    ['html', 'HTML'],
    ['react', 'React'],
    ['vue', 'Vue'],
] as const;
const STYLINGS = [
    ['tailwind', 'Tailwind'],
    ['css', 'CSS'],
] as const;

/** The selected layers as code to copy into a project. */
export const CodePanel = observed(function CodePanel() {
    const { t } = useTranslation();
    const { editor, state } = useSession();
    const [framework, setFramework] = useState<(typeof FRAMEWORKS)[number][0]>('html');
    const [styling, setStyling] = useState<(typeof STYLINGS)[number][0]>('tailwind');
    const [files, setFiles] = useState<{ path: string; text: string }[] | null>(null);
    const [failed, setFailed] = useState(false);
    const selected = [...state.selectedIds].join(' ');
    const version = state.sceneVersion;

    useEffect(() => {
        if (!selected) return;
        let active = true;
        // A layer being dragged changes many times a second.
        const timer = setTimeout(() => {
            layerCode(editor.graph, selected.split(' '), { framework, styling })
                .then((made) => {
                    if (!active) return;
                    setFailed(false);
                    setFiles(
                        made.flatMap(({ path, content }) =>
                            typeof content === 'string' ? [{ path, text: content }] : [],
                        ),
                    );
                })
                .catch((reason: unknown) => {
                    if (!active) return;
                    console.error(reason);
                    setFailed(true);
                });
        }, 300);
        return () => {
            active = false;
            clearTimeout(timer);
        };
    }, [editor, selected, version, framework, styling]);

    const copy = (text: string) =>
        void navigator.clipboard.writeText(text).then(
            () => toast.success(t('interface.code.copied')),
            () => toast.error(t('interface.code.copyFailed')),
        );

    if (!selected) return <p className="p-3 text-xs text-[var(--text-secondary)]">{t('interface.code.empty')}</p>;
    return (
        <div className="space-y-3 p-3">
            <div className="grid grid-cols-2 gap-2">
                <Choose
                    label={t('interface.code.framework')}
                    value={framework}
                    options={FRAMEWORKS}
                    onChange={setFramework}
                />
                <Choose label={t('interface.code.styling')} value={styling} options={STYLINGS} onChange={setStyling} />
            </div>
            {failed && (
                <p role="alert" className="text-xs text-[var(--danger-fg)]">
                    {t('interface.code.failed')}
                </p>
            )}
            {!failed &&
                files?.map(({ path, text }) => (
                    <figure key={path} className="min-w-0 rounded-md border border-[var(--border-default)]">
                        <figcaption className="flex items-center justify-between border-b border-[var(--border-default)] pl-2 text-xs text-[var(--text-secondary)]">
                            <span className="truncate">{path}</span>
                            <IconButton icon={Copy} label={t('interface.code.copy')} onClick={() => copy(text)} />
                        </figcaption>
                        <pre className="max-h-[60vh] overflow-auto bg-[var(--bg-subtle)] p-2 font-mono text-[11px] leading-relaxed scrollbar-thin">
                            {text}
                        </pre>
                    </figure>
                ))}
        </div>
    );
});
