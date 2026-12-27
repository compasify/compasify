import { BUILTIN_IO_FORMATS, IORegistry } from '@open-pencil/core/io';
import type { SceneGraph, SceneNode } from '@open-pencil/scene-graph';
import { Component, Library, Search } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { useTranslation } from '@/i18n';
import { loadEveryPage } from '@/lib/interface-design/pages';
import { observed, useInterfaceEditor, useSession } from './engine';

/** What the canvas takes a dropped component by. */
const COMPONENT_MIME = 'application/x-openpencil-component';
const PICTURE_SIZE = 160;
const io = new IORegistry(BUILTIN_IO_FORMATS);

/** The component drawn once it scrolls into view. */
function Picture({ node, graph }: { node: SceneNode; graph: SceneGraph }) {
    const editor = useInterfaceEditor();
    const place = useRef<HTMLSpanElement>(null);
    const [url, setUrl] = useState<string | null>(null);
    useEffect(() => {
        const element = place.current;
        if (!element) return;
        let made: string | null = null;
        let active = true;
        const draw = async () => {
            const { renderer } = editor;
            if (!renderer) return;
            const scale = Math.min(2, PICTURE_SIZE / Math.max(node.width, node.height, 1));
            const { data } = await io.exportContent(
                'png',
                { graph, target: { scope: 'node', nodeId: node.id } },
                { scale },
                { canvasKit: renderer.ck, renderer },
            );
            if (!active || typeof data === 'string') return;
            made = URL.createObjectURL(new Blob([new Uint8Array(data)], { type: 'image/png' }));
            setUrl(made);
        };
        const watcher = new IntersectionObserver(([entry]) => {
            if (!entry?.isIntersecting) return;
            watcher.disconnect();
            draw().catch((reason: unknown) => console.warn('A component could not be drawn', reason));
        });
        watcher.observe(element);
        return () => {
            active = false;
            watcher.disconnect();
            if (made) URL.revokeObjectURL(made);
        };
    }, [editor, graph, node.id, node.width, node.height]);
    return (
        <span
            ref={place}
            className="flex aspect-[4/3] items-center justify-center overflow-hidden rounded-md bg-[var(--bg-subtle)] p-1.5"
        >
            {url ? (
                <img src={url} alt="" draggable={false} className="max-h-full max-w-full object-contain" />
            ) : (
                <Component className="h-4 w-4 text-[var(--text-muted)]" />
            )}
        </span>
    );
}

/** Every component of the file. A click or a drag onto the canvas places one. */
export const AssetsPanel = observed(function AssetsPanel({
    editable,
    onOpenLibraries,
}: {
    editable: boolean;
    onOpenLibraries?: () => void;
}) {
    const { t, locale } = useTranslation();
    const { editor, middle, libraries } = useSession();
    const [query, setQuery] = useState('');
    void editor.state.sceneVersion;
    useEffect(() => void loadEveryPage(editor), [editor]);
    const { graph } = editor;
    const wanted = query.trim().toLocaleLowerCase();

    const groups = graph
        .getPages()
        .map((page) => {
            const found: SceneNode[] = [];
            const collect = (id: string) => {
                const node = graph.getNode(id);
                if (!node) return;
                // The variants of a set are chosen on the placed copy.
                if (node.type === 'COMPONENT' || node.type === 'COMPONENT_SET') found.push(node);
                else node.childIds.forEach(collect);
            };
            page.childIds.forEach(collect);
            return {
                page,
                nodes: found
                    .filter(({ name }) => name.toLocaleLowerCase().includes(wanted))
                    .sort((a, b) => a.name.localeCompare(b.name, locale)),
            };
        })
        .filter(({ nodes }) => nodes.length > 0);

    const shared = libraries
        .list()
        .map((revision) => ({
            revision,
            assets: libraries
                .components(revision)
                .filter(({ name }) => name.toLocaleLowerCase().includes(wanted))
                .sort((a, b) => a.name.localeCompare(b.name, locale)),
        }))
        .filter(({ assets }) => assets.length > 0);

    const sourceOf = (node: SceneNode) =>
        node.type === 'COMPONENT_SET' ? (editor.getDefaultVariantForComponentSet(node.id)?.id ?? null) : node.id;

    const place = (node: SceneNode) => {
        const id = sourceOf(node);
        const source = id ? graph.getNode(id) : null;
        if (!source) return;
        const { x, y } = middle();
        const made = editor.createInstanceFromComponent(
            source.id,
            Math.round(x - source.width / 2),
            Math.round(y - source.height / 2),
        );
        if (made) editor.select([made]);
    };

    return (
        <div className="flex min-h-0 flex-1 flex-col">
            <label className="flex h-9 shrink-0 items-center gap-2 border-b border-[var(--border-default)] px-3 text-[var(--text-muted)]">
                <Search className="h-3.5 w-3.5 shrink-0" />
                <input
                    className="w-full min-w-0 bg-transparent text-xs text-[var(--text-primary)] outline-none"
                    placeholder={t('interface.assets.search')}
                    aria-label={t('interface.assets.search')}
                    value={query}
                    onChange={(event) => setQuery(event.target.value)}
                />
            </label>
            {onOpenLibraries && (
                <button
                    type="button"
                    className="flex h-9 shrink-0 items-center gap-2 border-b border-[var(--border-default)] px-3 text-left text-xs font-medium hover:bg-[var(--bg-hover)]"
                    onClick={onOpenLibraries}
                >
                    <Library className="h-3.5 w-3.5 text-[var(--text-muted)]" />
                    {t('interface.libraries.title')}
                </button>
            )}
            <div className="min-h-0 flex-1 overflow-y-auto p-3 scrollbar-thin">
                {groups.length === 0 && shared.length === 0 && (
                    <p className="text-xs text-[var(--text-muted)]">
                        {t(wanted ? 'interface.assets.noMatch' : 'interface.assets.empty')}
                    </p>
                )}
                {groups.map(({ page, nodes }) => (
                    <section key={page.id} className="mb-4">
                        <h3 className="mb-1.5 truncate text-xs font-medium text-[var(--text-secondary)]">
                            {page.name}
                        </h3>
                        <ul className="grid grid-cols-2 gap-2">
                            {nodes.map((node) => (
                                <li key={node.id} className="min-w-0">
                                    <button
                                        type="button"
                                        disabled={!editable}
                                        draggable={editable}
                                        title={node.symbolDescription || node.name}
                                        className="w-full rounded-lg p-1 text-left hover:bg-[var(--bg-hover)]"
                                        onDragStart={(event) => {
                                            const id = sourceOf(node);
                                            if (id) event.dataTransfer.setData(COMPONENT_MIME, id);
                                            event.dataTransfer.effectAllowed = 'copy';
                                        }}
                                        onClick={() => place(node)}
                                    >
                                        <Picture node={node} graph={graph} />
                                        <span className="mt-1 block truncate text-xs">{node.name}</span>
                                    </button>
                                </li>
                            ))}
                        </ul>
                    </section>
                ))}
                {shared.map(({ revision, assets }) => (
                    <section key={revision.manifest.libraryId} className="mb-4">
                        <h3 className="mb-1.5 flex items-center gap-1.5 text-xs font-medium text-[var(--text-secondary)]">
                            <Library className="h-3.5 w-3.5 shrink-0" />
                            <span className="truncate">{revision.manifest.name}</span>
                        </h3>
                        <ul className="grid grid-cols-2 gap-2">
                            {assets.map((asset) => {
                                const node = revision.graph.getNode(asset.sourceId);
                                return (
                                    <li key={asset.key} className="min-w-0">
                                        <button
                                            type="button"
                                            disabled={!editable}
                                            title={asset.description || asset.name}
                                            className="w-full rounded-lg p-1 text-left hover:bg-[var(--bg-hover)]"
                                            onClick={() => libraries.place(revision, asset.key, middle())}
                                        >
                                            {node && <Picture node={node} graph={revision.graph} />}
                                            <span className="mt-1 block truncate text-xs">{asset.name}</span>
                                        </button>
                                    </li>
                                );
                            })}
                        </ul>
                    </section>
                ))}
            </div>
        </div>
    );
});
