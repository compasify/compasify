import { type Editor, reapplyInstanceComponentProperties } from '@open-pencil/core';
import { readFigFile } from '@open-pencil/core/io/formats/fig';
import {
    bindLibraryRevision,
    type ComponentLibraryRevision,
    createLibraryRevision,
    diffLibraryManifests,
    ensureLibraryAssetKeys,
    existingAssetKey,
    importLibraryAssets,
    isLibraryComponentAsset,
    keepLibraryPublication,
    type LibraryAssetDescriptor,
    materializeLibraryAsset,
    planOutdatedLibraryInstances,
    publishableLibraryCollections,
    publishableLibraryRoots,
    publishableLibraryStyles,
    readPublishedLibraryRevision,
    readSourceLibraryPublication,
    updateLibraryDefinitions,
} from '@open-pencil/core/library';
import { styleAssetKey, variableAssetKey } from '@open-pencil/scene-graph/asset-keys';
import { sharedStyleTypeForKind } from '@open-pencil/scene-graph/shared-styles';
import type { LibraryAssetSource } from '@open-pencil/vue/controls/library-assets';
import { shallowReactive } from 'vue';
import { apiRequest } from '@/lib/http';
import { loadEveryPage } from './pages';

/** A library is an interface design whose page published its components, styles and variables. */
export const libraryIdOf = (pageId: number) => `page-${pageId}`;
export const pageOfLibrary = (libraryId: string): number | null =>
    Number(/^page-(\d+)$/.exec(libraryId)?.[1] ?? NaN) || null;

/** The version of itself a design published, or null when this page never did (its file may be a copy). */
export function publishedRevision(editor: Editor, pageId: number): string | null {
    const kept = readSourceLibraryPublication(editor.graph);
    return kept?.libraryId === libraryIdOf(pageId) ? kept.revisionId : null;
}

/** Reads what the design of another page last published. */
export async function fetchLibrary(libraryId: string): Promise<ComponentLibraryRevision | null> {
    const pageId = pageOfLibrary(libraryId);
    if (!pageId) return null;
    const { data } = await apiRequest<{ file_url: string | null }>(`/docs/${pageId}/interface`);
    if (!data?.file_url) return null;
    const answer = await fetch(data.file_url, { credentials: 'same-origin' });
    if (!answer.ok) return null;
    const graph = await readFigFile(new File([await answer.blob()], 'library.fig'), { populate: 'none' });
    const revision = await readPublishedLibraryRevision(graph);
    return revision?.manifest.libraryId === libraryId ? revision : null;
}

export type LibraryState = 'loading' | 'ready' | 'missing';

/** The libraries one open design uses, each at the newest version its page published. */
export class DesignLibraries {
    private readonly found = shallowReactive(new Map<string, ComponentLibraryRevision>());
    private readonly states = shallowReactive(new Map<string, LibraryState>());

    constructor(
        private readonly editor: Editor,
        private readonly fetchRevision = fetchLibrary,
    ) {}

    private get graph() {
        return this.editor.graph;
    }

    isEnabled(libraryId: string): boolean {
        return this.graph.enabledLibraries.get(libraryId)?.enabled ?? false;
    }

    stateOf(libraryId: string): LibraryState | undefined {
        return this.states.get(libraryId);
    }

    /** Those the design uses that could be read. */
    list(): ComponentLibraryRevision[] {
        return [...this.found.values()].filter(({ manifest }) => this.isEnabled(manifest.libraryId));
    }

    /** Reads the libraries in use that were not read yet, or all of them again. */
    async load(again = false): Promise<void> {
        const wanted = [...this.graph.enabledLibraries.values()].filter(
            ({ libraryId, enabled }) => enabled && pageOfLibrary(libraryId) && (again || !this.states.has(libraryId)),
        );
        await Promise.all(wanted.map(({ libraryId }) => this.read(libraryId)));
    }

    private async read(libraryId: string): Promise<ComponentLibraryRevision | null> {
        if (!this.found.has(libraryId)) this.states.set(libraryId, 'loading');
        const revision = await this.fetchRevision(libraryId).catch((reason: unknown) => {
            console.warn('A library could not be read', reason);
            return null;
        });
        if (revision) this.found.set(libraryId, revision);
        this.states.set(libraryId, this.found.has(libraryId) ? 'ready' : 'missing');
        return revision;
    }

    /** Starts using a library. False when its page holds none the person may read. */
    async enable(libraryId: string): Promise<boolean> {
        const revision = await this.read(libraryId);
        if (!revision) return false;
        this.change('Use library', () => {
            const before = this.graph.enabledLibraries.get(libraryId);
            // What came from it earlier is still at the version it came from.
            if (before) this.graph.enabledLibraries.set(libraryId, { ...before, enabled: true });
            else bindLibraryRevision(this.graph, revision);
        });
        return true;
    }

    /** Stops offering a library. What came from it stays in the design. */
    disable(libraryId: string) {
        this.change('Stop using library', () => {
            const before = this.graph.enabledLibraries.get(libraryId);
            if (before) this.graph.enabledLibraries.set(libraryId, { ...before, enabled: false });
        });
    }

    private change(label: string, run: () => void) {
        this.editor.recordEdit({ label, selection: 'keep' }, () => this.editor.updateEnabledLibraries(run));
        this.editor.requestRender();
    }

    /** Whether the library published something since the version this design uses. */
    isOutdated(libraryId: string): boolean {
        const revision = this.found.get(libraryId);
        const used = this.graph.enabledLibraries.get(libraryId);
        return !!revision && !!used?.enabled && used.revisionId !== revision.manifest.revisionId;
    }

    /** Runs what brings assets in, leaving an outdated library outdated until it is updated as a whole. */
    private bringIn<T>(revision: ComponentLibraryRevision, run: () => T): T {
        const { libraryId } = revision.manifest;
        const before = this.graph.enabledLibraries.get(libraryId);
        const result = run();
        if (before) this.editor.updateEnabledLibraries((all) => all.set(libraryId, before));
        return result;
    }

    components(revision: ComponentLibraryRevision): LibraryAssetDescriptor[] {
        return revision.manifest.assets.filter(isLibraryComponentAsset);
    }

    /** Places a component of a library with its middle at `at`, and returns the copy. */
    place(revision: ComponentLibraryRevision, assetKey: string, at: { x: number; y: number }): string | null {
        const { editor } = this;
        return editor.recordEdit({ label: 'Insert component', selection: 'restore' }, () => {
            const { componentId } = this.bringIn(revision, () =>
                materializeLibraryAsset(this.graph, revision, assetKey),
            );
            const source = this.graph.getNode(componentId);
            if (!source) return null;
            const made = editor.createInstanceFromComponent(
                componentId,
                Math.round(at.x - source.width / 2),
                Math.round(at.y - source.height / 2),
            );
            if (made) editor.select([made]);
            return made ?? null;
        });
    }

    /** Brings everything that came from the library to its newest version, keeping what was changed on copies. */
    async update(libraryId: string): Promise<void> {
        const revision = this.found.get(libraryId);
        if (!revision) return;
        await loadEveryPage(this.editor);
        const { editor, graph } = this;
        this.change('Update library', () => {
            const { replaced } = updateLibraryDefinitions(graph, revision);
            if (replaced.length === 0) return;
            for (const key of replaced) materializeLibraryAsset(graph, revision, key);
            for (const { instanceId, componentId } of planOutdatedLibraryInstances(
                graph,
                revision,
                new Set(replaced),
            )) {
                graph.swapInstanceComponent(instanceId, componentId);
                reapplyInstanceComponentProperties(editor, instanceId);
            }
        });
    }

    /** How many components, styles and variable collections this design could publish. */
    publishable() {
        return {
            components: publishableLibraryRoots(this.graph).length,
            styles: publishableLibraryStyles(this.graph).length,
            collections: publishableLibraryCollections(this.graph).length,
        };
    }

    /** Publishes this design as the library of its page. False when nothing changed since the last time. */
    async publish(pageId: number, name: string): Promise<boolean> {
        const { editor, graph } = this;
        await loadEveryPage(editor);
        const libraryId = libraryIdOf(pageId);
        const isOwn = publishedRevision(editor, pageId) !== null;
        const last = isOwn ? await readPublishedLibraryRevision(graph).catch(() => null) : null;
        editor.recordEdit({ label: 'Publish library', selection: 'keep' }, () => {
            ensureLibraryAssetKeys(graph);
            // Until now a key may come from where the layer is in the file, which changes as people
            // edit together; designs that use the library must find the same asset every time.
            const taken = new Set<string>();
            for (const node of [...publishableLibraryRoots(graph), ...publishableLibraryStyles(graph)]) {
                const known = node.sharedStyleType ? styleAssetKey(node) : existingAssetKey(node);
                if (!known) continue;
                // A copy of a component is another asset.
                const key = taken.has(known) ? `${known}/${node.id}` : known;
                taken.add(key);
                if (node.componentKey !== key) graph.updateNode(node.id, { componentKey: key });
            }
        });
        const revision = await createLibraryRevision({
            graph,
            libraryId,
            name,
            previousRevisionId: last?.manifest.revisionId ?? null,
        });
        const isSame =
            last?.manifest.name === name && diffLibraryManifests(last.manifest, revision.manifest).length === 0;
        if (isSame) return false;
        editor.recordEdit({ label: 'Publish library', selection: 'keep' }, () =>
            keepLibraryPublication(graph, revision),
        );
        return true;
    }

    /** What pickers of styles and variables offer besides the design's own. */
    readonly source: LibraryAssetSource = {
        styles: (kind) => {
            const type = sharedStyleTypeForKind(kind);
            const held = this.heldAssets();
            return this.list().flatMap((revision) =>
                revision.manifest.assets.flatMap((asset) => {
                    const layer = asset.type === 'STYLE' ? revision.graph.getNode(asset.sourceId) : undefined;
                    if (layer?.sharedStyleType !== type || !layer.source.id) return [];
                    if (held.has(`${revision.manifest.libraryId}\n${asset.key}`)) return [];
                    return [
                        {
                            id: `${revision.manifest.libraryId}\n${layer.source.id}`,
                            libraryName: revision.manifest.name,
                            name: asset.name,
                        },
                    ];
                }),
            );
        },
        variables: (types) => {
            const held = new Set(this.graph.getLiveVariables().flatMap(({ key }) => key ?? []));
            return this.list().flatMap((revision) => {
                const published = new Set(
                    revision.manifest.assets
                        .filter(({ type }) => type === 'VARIABLE_COLLECTION')
                        .map(({ sourceId }) => sourceId),
                );
                return revision.graph.getLiveVariables().flatMap((variable) => {
                    if (!types.includes(variable.type) || !published.has(variable.collectionId)) return [];
                    if (held.has(variableAssetKey(variable))) return [];
                    return [
                        {
                            id: `${revision.manifest.libraryId}\n${variable.id}`,
                            libraryName: revision.manifest.name,
                            collection: revision.graph.variableCollections.get(variable.collectionId)?.name ?? '',
                            name: variable.name,
                            type: variable.type,
                        },
                    ];
                });
            });
        },
        importStyle: (id) => this.importOne(id, 'styles'),
        importVariable: (id) => this.importOne(id, 'variables'),
    };

    private heldAssets(): Set<string> {
        const held = new Set<string>();
        for (const { sharedStyleType, librarySource } of this.graph.getAllNodes())
            if (sharedStyleType !== null && librarySource)
                held.add(`${librarySource.identity.libraryId}\n${librarySource.identity.assetKey}`);
        return held;
    }

    private importOne(option: string, kind: 'styles' | 'variables'): string | undefined {
        const [libraryId = '', id = ''] = option.split('\n');
        const revision = this.found.get(libraryId);
        if (!revision) return undefined;
        const made = this.editor.recordEdit({ label: 'Use library', selection: 'keep' }, () =>
            this.bringIn(revision, () => importLibraryAssets(this.graph, revision, { [kind]: [id] })),
        );
        this.editor.requestRender();
        return made[kind].get(id);
    }
}
