import { Head, Link } from '@inertiajs/react';
import { BookOpen, Clock, EyeOff, FileText, LayoutTemplate, Lock, Plus, Star, Trash2, Upload } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { DocsLayout } from '@/components/docs/DocsLayout';
import { PageImportModal } from '@/components/docs/PageImportModal';
import { TemplateCard, TemplateGalleryModal } from '@/components/docs/TemplateGalleryModal';
import { useCreatePage } from '@/components/docs/useCreatePage';
import { ProjectAvatar } from '@/components/icons/JiraIcons';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';
import {
    DOCS_COMMAND_ACTIONS_EVENT,
    type DocsCommandAction,
    type DocsIndexPayload,
    type PageTreeItem,
} from '@/types/docs';

function PageCard({ page }: { page: PageTreeItem }) {
    const { t, locale } = useTranslation();
    return (
        <Link
            href={page.url}
            data-testid={`doc-card-${page.id}`}
            className="flex flex-col gap-2 rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-3 transition-shadow hover:shadow-[var(--shadow-md)]"
        >
            <div className="flex items-center gap-2">
                <span className="text-xl leading-none">{page.icon_emoji ?? '📄'}</span>
                <span className="min-w-0 flex-1 truncate text-sm font-semibold text-[var(--text-primary)]">
                    {page.title || t('docs.untitled')}
                </span>
                {page.is_favorite && <Star className="h-3.5 w-3.5 shrink-0 fill-[#E2B203] text-[#E2B203]" />}
            </div>
            <div className="flex items-center gap-2 text-[11px] text-[var(--text-muted)]">
                <Clock className="h-3 w-3" />
                <span>
                    {t('docs.updatedAt', {
                        date: new Date(page.updated_at).toLocaleString(locale === 'vi' ? 'vi-VN' : 'en-US', {
                            dateStyle: 'medium',
                            timeStyle: 'short',
                        }),
                    })}
                </span>
                {page.access === 'private' && <EyeOff className="ml-auto h-3 w-3" />}
                {page.is_locked && <Lock className="h-3 w-3" />}
            </div>
        </Link>
    );
}

export default function DocsIndex({ docs }: { docs: DocsIndexPayload }) {
    const { t } = useTranslation();
    const { space, tree, recent, templates, canCreate } = docs;
    const { createPage, creating } = useCreatePage(space);
    const createPageRef = useRef(createPage);
    createPageRef.current = createPage;
    const [galleryOpen, setGalleryOpen] = useState(false);
    const [importOpen, setImportOpen] = useState(false);
    const favorites = tree.filter((p) => p.is_favorite && !p.archived_at);
    const isProject = space.scope === 'project' && space.project;
    const title = isProject ? t('docs.projectDocsOf', { name: space.project!.name }) : t('docs.workspaceDocs');

    useEffect(() => {
        if (!canCreate) return;
        const actions: DocsCommandAction[] = [
            {
                id: 'docs-new-page',
                label: t('docs.newPage'),
                icon: 'file-plus',
                onSelect: () => void createPageRef.current(),
            },
            {
                id: 'docs-import',
                label: t('commandPalette.docsImport'),
                icon: 'upload',
                onSelect: () => setImportOpen(true),
            },
        ];
        (window as unknown as Record<string, unknown>).__compasifyDocsCommandActions = actions;
        window.dispatchEvent(new CustomEvent(DOCS_COMMAND_ACTIONS_EVENT, { detail: actions }));
        return () => {
            (window as unknown as Record<string, unknown>).__compasifyDocsCommandActions = [];
            window.dispatchEvent(new CustomEvent(DOCS_COMMAND_ACTIONS_EVENT, { detail: [] }));
        };
    }, [canCreate, t]);

    return (
        <DocsLayout
            space={space}
            project={docs.project ?? null}
            tree={tree}
            canCreate={canCreate}
            onCreatePage={(parentId) => void createPage({ parentId })}
        >
            <Head title={title} />
            <main className="min-w-0 flex-1 px-4 py-6 sm:px-8" data-testid="docs-index">
                <div className="mx-auto max-w-5xl space-y-8">
                    <div className="flex flex-wrap items-center justify-between gap-3">
                        <div className="flex items-center gap-3">
                            {isProject ? (
                                <ProjectAvatar
                                    projectId={space.project!.id}
                                    projectKey={space.project!.key}
                                    name={space.project!.name}
                                    color={space.project!.avatar_color}
                                    avatarUrl={space.project!.avatar_url}
                                    size="md"
                                />
                            ) : (
                                <span className="flex h-9 w-9 items-center justify-center rounded-md bg-[var(--accent-subtle)]">
                                    <BookOpen className="h-5 w-5 text-[var(--accent-fg)]" />
                                </span>
                            )}
                            <div>
                                <h1 className="text-xl font-bold text-[var(--text-primary)]">{title}</h1>
                                <p className="text-sm text-[var(--text-secondary)]">
                                    {isProject ? t('docs.index.projectSubtitle') : t('docs.index.workspaceSubtitle')}
                                </p>
                            </div>
                        </div>
                        <div className="flex flex-wrap items-center gap-2">
                            {!isProject && (
                                <Button asChild variant="outline" data-testid="docs-index-trash-link">
                                    <Link href="/docs/trash">
                                        <Trash2 className="h-4 w-4" />
                                        {t('docs.tree.workspaceTrash')}
                                    </Link>
                                </Button>
                            )}
                            {canCreate && (
                                <>
                                    <Button
                                        type="button"
                                        variant="outline"
                                        onClick={() => setImportOpen(true)}
                                        data-testid="docs-import-button"
                                    >
                                        <Upload className="h-4 w-4" />
                                        {t('docs.header.importDocs')}
                                    </Button>
                                    <Button
                                        type="button"
                                        variant="outline"
                                        onClick={() => setGalleryOpen(true)}
                                        data-testid="docs-open-templates"
                                    >
                                        <LayoutTemplate className="h-4 w-4" />
                                        {t('docs.templates.fromTemplate')}
                                    </Button>
                                    <Button
                                        type="button"
                                        disabled={creating}
                                        onClick={() => void createPage()}
                                        data-testid="docs-create-page"
                                    >
                                        <Plus className="h-4 w-4" />
                                        {t('docs.newPage')}
                                    </Button>
                                </>
                            )}
                        </div>
                    </div>

                    <section className="space-y-3">
                        <h2 className="flex items-center gap-2 text-sm font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                            <Clock className="h-4 w-4" />
                            {t('docs.index.recent')}
                        </h2>
                        {recent.length === 0 ? (
                            <div className="flex flex-col items-center gap-3 rounded-lg border border-dashed border-[var(--border-default)] px-6 py-10 text-center">
                                <FileText className="h-8 w-8 text-[var(--text-muted)]" />
                                <p className="text-sm font-medium text-[var(--text-primary)]">
                                    {t('docs.index.emptyTitle')}
                                </p>
                                <p className="max-w-md text-xs text-[var(--text-secondary)]">
                                    {t('docs.index.emptyDesc')}
                                </p>
                                {canCreate && (
                                    <Button
                                        type="button"
                                        size="sm"
                                        onClick={() => void createPage()}
                                        disabled={creating}
                                    >
                                        <Plus className="h-3.5 w-3.5" />
                                        {t('docs.newPage')}
                                    </Button>
                                )}
                            </div>
                        ) : (
                            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3">
                                {recent.map((p) => (
                                    <PageCard key={p.id} page={p} />
                                ))}
                            </div>
                        )}
                    </section>

                    {favorites.length > 0 && (
                        <section className="space-y-3">
                            <h2 className="flex items-center gap-2 text-sm font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                <Star className="h-4 w-4" />
                                {t('docs.index.favorites')}
                            </h2>
                            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3">
                                {favorites.map((p) => (
                                    <PageCard key={p.id} page={p} />
                                ))}
                            </div>
                        </section>
                    )}

                    {canCreate && templates.length > 0 && (
                        <section className="space-y-3">
                            <div className="flex items-center justify-between">
                                <h2 className="flex items-center gap-2 text-sm font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                    <LayoutTemplate className="h-4 w-4" />
                                    {t('docs.templates.title')}
                                </h2>
                                <Button type="button" variant="link" size="sm" onClick={() => setGalleryOpen(true)}>
                                    {t('docs.templates.browseAll')}
                                </Button>
                            </div>
                            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-4">
                                {templates.slice(0, 8).map((tp) => (
                                    <TemplateCard
                                        key={tp.id}
                                        template={tp}
                                        disabled={creating}
                                        onSelect={() => void createPage({ templateId: tp.id })}
                                    />
                                ))}
                            </div>
                        </section>
                    )}
                </div>
            </main>

            <TemplateGalleryModal
                open={galleryOpen}
                onOpenChange={setGalleryOpen}
                templates={templates}
                creating={creating}
                onBlankPage={() => void createPage()}
                onUseTemplate={(tp) => void createPage({ templateId: tp.id })}
            />

            <PageImportModal open={importOpen} onOpenChange={setImportOpen} space={space} tree={tree} />
        </DocsLayout>
    );
}
