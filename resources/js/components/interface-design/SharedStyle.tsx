import type { SceneNode, SharedStyleKind } from '@open-pencil/scene-graph';
import { sharedStyleLayers } from '@open-pencil/scene-graph/shared-styles';
import { MIXED } from '@open-pencil/vue/controls/node-props';
import { useSharedStyleBinding } from '@open-pencil/vue/controls/shared-style';
import { Pencil, Plus, RefreshCw, SwatchBook, Trash2, Unlink } from 'lucide-react';
import { useState } from 'react';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { useTranslation } from '@/i18n';
import { paintCss } from '@/lib/interface-design/color';
import { createStyle, deleteStyle, isLibraryStyle, renameStyle, updateStyle } from '@/lib/interface-design/styles';
import { cn } from '@/lib/utils';
import { observed, useEngine, useInterfaceEditor } from './engine';
import { IconButton, TextField } from './fields';

function Sample({ node }: { node: SceneNode | undefined }) {
    if (node?.sharedStyleType === 'TEXT')
        return (
            <span
                className="w-5 shrink-0 text-center"
                style={{ fontFamily: node.fontFamily, fontWeight: node.fontWeight }}
            >
                Ag
            </span>
        );
    const paint = node?.sharedStyleType === 'FILL' ? node.fills.at(-1) : undefined;
    return paint ? (
        <span
            className="h-4 w-4 shrink-0 rounded-full border border-[var(--border-default)]"
            style={{ background: paintCss(paint) }}
        />
    ) : (
        <SwatchBook className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
    );
}

/** The style that a fill, stroke, text, effect or layout guide follows, and every style there is to choose from. */
export const SharedStyle = observed(function SharedStyle({ kind }: { kind: SharedStyleKind }) {
    const { t } = useTranslation();
    const editor = useInterfaceEditor();
    const { active, styles, libraryStyles, styleId, bind, bindLibrary, unbind } = useEngine(() =>
        useSharedStyleBinding(kind),
    );
    const [open, setOpen] = useState(false);
    const [query, setQuery] = useState('');
    const [renamed, setRenamed] = useState<string | null>(null);
    const [name, setName] = useState('');
    void editor.state.sceneVersion;
    if (!active.value) return null;

    const current = styleId.value;
    const own = styles.value;
    const offered = libraryStyles.value;
    const layers = sharedStyleLayers(editor.graph);
    const chosen = own.find(({ id }) => id === current);
    const from = [...editor.state.selectedIds][0];
    const node = from ? editor.graph.getNode(from) : undefined;
    const main = ({ fill: 'fills', stroke: 'strokes', effect: 'effects', grid: 'layoutGrids' } as const)[
        kind as Exclude<SharedStyleKind, 'text'>
    ];
    const isBlank = main !== undefined && node?.[main].length === 0;
    // With nothing to choose and nothing to make a style of, the row says nothing.
    if (isBlank && own.length + offered.length === 0) return null;
    const matches = (text: string) => text.toLocaleLowerCase().includes(query.trim().toLocaleLowerCase());
    const create = () => {
        if (!from || !name.trim()) return;
        createStyle(editor, kind, from, name.trim());
        setName('');
        setOpen(false);
    };
    return (
        <div className="flex items-center gap-1">
            <Popover open={open} onOpenChange={setOpen}>
                <PopoverTrigger asChild>
                    <button
                        type="button"
                        aria-label={t('interface.style.title')}
                        className="flex h-7 min-w-0 flex-1 items-center gap-1.5 rounded-md border border-[var(--border-default)] px-2 text-left text-xs hover:bg-[var(--bg-hover)]"
                    >
                        <Sample node={chosen && layers.get(chosen.id)} />
                        <span className={cn('min-w-0 flex-1 truncate', !chosen && 'text-[var(--text-muted)]')}>
                            {current === MIXED ? t('interface.mixed') : (chosen?.name ?? t('interface.style.none'))}
                        </span>
                    </button>
                </PopoverTrigger>
                <PopoverContent side="left" align="start" sideOffset={12} className="w-72 p-2">
                    {own.length + offered.length > 6 && (
                        <input
                            className="mb-1 h-8 w-full rounded-md bg-[var(--bg-subtle)] px-2 text-xs outline-none"
                            placeholder={t('interface.style.search')}
                            aria-label={t('interface.style.search')}
                            value={query}
                            onChange={(event) => setQuery(event.target.value)}
                        />
                    )}
                    <ul className="max-h-72 overflow-y-auto scrollbar-thin">
                        {own.length + offered.length === 0 && (
                            <li className="p-2 text-xs text-[var(--text-muted)]">{t('interface.style.empty')}</li>
                        )}
                        {own
                            .filter((style) => matches(style.name))
                            .map((style) => (
                                <li
                                    key={style.id}
                                    className={cn(
                                        'group flex min-h-8 items-center rounded-md hover:bg-[var(--bg-hover)]',
                                        style.id === current && 'bg-[var(--accent-subtle)]',
                                    )}
                                >
                                    {renamed === style.id ? (
                                        <TextField
                                            label={t('interface.style.name')}
                                            value={style.name}
                                            onCommit={(next) => {
                                                if (next.trim()) renameStyle(editor, style.id, next.trim());
                                                setRenamed(null);
                                            }}
                                        />
                                    ) : (
                                        <button
                                            type="button"
                                            className="flex min-w-0 flex-1 items-center gap-2 px-2 py-1.5 text-left text-xs"
                                            onClick={() => {
                                                bind(style.id);
                                                setOpen(false);
                                            }}
                                        >
                                            <Sample node={layers.get(style.id)} />
                                            <span className="truncate">{style.name}</span>
                                        </button>
                                    )}
                                    {!isLibraryStyle(editor, style.id) && renamed !== style.id && (
                                        <span className="hidden shrink-0 group-focus-within:flex group-hover:flex pointer-coarse:flex">
                                            <IconButton
                                                icon={RefreshCw}
                                                label={t('interface.style.update', { name: style.name })}
                                                disabled={style.id === current}
                                                onClick={() => from && void updateStyle(editor, kind, style.id, from)}
                                            />
                                            <IconButton
                                                icon={Pencil}
                                                label={t('interface.style.rename', { name: style.name })}
                                                onClick={() => setRenamed(style.id)}
                                            />
                                            <IconButton
                                                icon={Trash2}
                                                label={t('interface.style.delete', { name: style.name })}
                                                onClick={() => void deleteStyle(editor, style.id)}
                                            />
                                        </span>
                                    )}
                                </li>
                            ))}
                        {offered
                            .filter((style) => matches(style.name))
                            .map((style, index, all) => (
                                <li key={style.id}>
                                    {style.libraryName !== all[index - 1]?.libraryName && (
                                        <p className="truncate px-2 pt-2 pb-1 text-xs text-[var(--text-muted)]">
                                            {style.libraryName}
                                        </p>
                                    )}
                                    <button
                                        type="button"
                                        className="flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left text-xs hover:bg-[var(--bg-hover)]"
                                        onClick={() => {
                                            bindLibrary(style.id);
                                            setOpen(false);
                                        }}
                                    >
                                        <SwatchBook className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                                        <span className="truncate">{style.name}</span>
                                    </button>
                                </li>
                            ))}
                    </ul>
                    <form
                        className="mt-2 flex items-center gap-1 border-t border-[var(--border-default)] pt-2"
                        onSubmit={(event) => {
                            event.preventDefault();
                            create();
                        }}
                    >
                        <input
                            className="h-8 min-w-0 flex-1 rounded-md border border-[var(--border-default)] bg-[var(--bg-canvas)] px-2 text-xs outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-primary)]"
                            placeholder={t('interface.style.create')}
                            aria-label={t('interface.style.create')}
                            maxLength={120}
                            value={name}
                            onChange={(event) => setName(event.target.value)}
                            onKeyDown={(event) => event.stopPropagation()}
                        />
                        <IconButton icon={Plus} label={t('interface.add')} type="submit" disabled={!name.trim()} />
                    </form>
                </PopoverContent>
            </Popover>
            {chosen && <IconButton icon={Unlink} label={t('interface.style.detach')} onClick={unbind} />}
        </div>
    );
});
