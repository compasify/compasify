import { Head, Link, router, usePage } from '@inertiajs/react';
import {
    BadgeCheck,
    BarChart2,
    BookOpen,
    Clock,
    ExternalLink,
    EyeOff,
    FileText,
    Home,
    LayoutTemplate,
    Lock,
    Newspaper,
    Plus,
    Search,
    Settings,
    Sparkles,
    Star,
    Tag,
    Trash2,
    Upload,
} from 'lucide-react';
import { lazy, Suspense, useEffect, useMemo, useRef, useState } from 'react';
import { DocsLayout } from '@/components/docs/DocsLayout';
import { DocsSearchFilterBar } from '@/components/docs/DocsSearchFilterBar';
import { ApprovalStatusBadge, VerificationStatusBadge } from '@/components/docs/PageApprovalPanel';
import { PageImportModal } from '@/components/docs/PageImportModal';
import { SpaceSettingsModal } from '@/components/docs/SpaceSettingsModal';
import { TemplateCard, TemplateGalleryModal, TemplateVariablesDialog } from '@/components/docs/TemplateGalleryModal';
import { useCreatePage } from '@/components/docs/useCreatePage';
import { ProjectAvatar } from '@/components/icons/JiraIcons';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';

const DocsAiAssistantDrawer = lazy(() =>
    import('@/components/docs/DocsAiAssistantDrawer').then((m) => ({ default: m.DocsAiAssistantDrawer })),
);
import { useTranslation } from '@/i18n';
import { docsAnalyticsUrl, docsSpaceUrl, extractTemplateInputVariables, isGuestUser } from '@/lib/docsApi';
import type { SharedPageProps } from '@/types/auth';
import {
    DOCS_COMMAND_ACTIONS_EVENT,
    type DocsCommandAction,
    type DocsIndexPayload,
    type PageTemplateDto,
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
                {page.verification_status === 'verified' && (
                    <BadgeCheck className="h-3.5 w-3.5 shrink-0 text-[var(--status-done-fg)]" />
                )}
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

function initialTabFromUrl(): 'overview' | 'blog' | 'search' {
    if (typeof window === 'undefined') return 'overview';
    const raw = new URL(window.location.href).searchParams.get('tab');
    if (raw === 'blog' || raw === 'search') return raw;
    return 'overview';
}

export default function DocsIndex({ docs }: { docs: DocsIndexPayload }) {
    const { t, locale } = useTranslation();
    const { props } = usePage<SharedPageProps>();
    const isGuest = isGuestUser(props.auth);
    const { space, spaces = [], tree, recent, templates, canCreate, canAdminSpace = false } = docs;
    const { createPage, creating } = useCreatePage(space);
    const createPageRef = useRef(createPage);
    createPageRef.current = createPage;

    const [activeTab, setActiveTab] = useState<'overview' | 'blog' | 'search'>(initialTabFromUrl);
    const [galleryOpen, setGalleryOpen] = useState(false);
    const [importOpen, setImportOpen] = useState(false);
    const [aiDrawerOpen, setAiDrawerOpen] = useState(false);
    const [spaceModalState, setSpaceModalState] = useState<{ open: boolean; mode: 'create' | 'manage' }>({
        open: false,
        mode: 'create',
    });
    const [pendingVarTemplate, setPendingVarTemplate] = useState<PageTemplateDto | null>(null);

    const favorites = useMemo(() => tree.filter((p) => p.is_favorite && !p.archived_at), [tree]);
    const blogPosts = useMemo(() => {
        if (Array.isArray(docs.blogPosts)) return docs.blogPosts;
        return tree
            .filter((p) => p.content_type === 'blog_post' && !p.archived_at)
            .sort((a, b) => (b.published_at ?? b.updated_at).localeCompare(a.published_at ?? a.updated_at));
    }, [docs.blogPosts, tree]);
    const homePageItem = useMemo(
        () => (space.home_page_id ? (tree.find((p) => p.id === space.home_page_id) ?? null) : null),
        [space.home_page_id, tree],
    );

    const isProject = space.scope === 'project' && space.project;
    const title =
        space.name ?? (isProject ? t('docs.projectDocsOf', { name: space.project!.name }) : t('docs.workspaceDocs'));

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

    const handleTemplateSelect = (tp: PageTemplateDto) => {
        if (extractTemplateInputVariables(tp).length > 0) {
            setPendingVarTemplate(tp);
            return;
        }
        void createPage({ templateId: tp.id });
    };

    return (
        <DocsLayout
            space={space}
            spaces={spaces}
            project={docs.project ?? null}
            tree={tree}
            canCreate={canCreate}
            canAdminSpace={canAdminSpace}
            onCreatePage={(parentId) => void createPage({ parentId })}
            onOpenSpaceSettings={() => setSpaceModalState({ open: true, mode: 'manage' })}
            onCreateSpace={() => setSpaceModalState({ open: true, mode: 'create' })}
        >
            <Head title={title} />
            <main className="min-w-0 flex-1 px-4 py-6 sm:px-8" data-testid="docs-index">
                <div className="mx-auto max-w-5xl space-y-6">
                    {/* Header */}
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
                                <span className="flex h-10 w-10 items-center justify-center rounded-lg bg-[var(--accent-subtle)] text-xl">
                                    {space.icon_emoji ?? <BookOpen className="h-5 w-5 text-[var(--accent-fg)]" />}
                                </span>
                            )}
                            <div>
                                <div className="flex flex-wrap items-center gap-2">
                                    <h1 className="text-xl font-bold text-[var(--text-primary)]">{title}</h1>
                                    {space.key && (
                                        <Badge variant="outline" className="font-mono text-[11px]">
                                            {space.key}
                                        </Badge>
                                    )}
                                </div>
                                <p className="text-sm text-[var(--text-secondary)]">
                                    {space.description ||
                                        (isProject
                                            ? t('docs.index.projectSubtitle')
                                            : t('docs.index.workspaceSubtitle'))}
                                </p>
                            </div>
                        </div>

                        <div className="flex flex-wrap items-center gap-2">
                            {spaces.length > 1 && (
                                <Select
                                    value={space.key ?? (space.id ? String(space.id) : 'WORKSPACE')}
                                    onValueChange={(val) => {
                                        const target = spaces.find((s) => s.key === val || String(s.id) === val);
                                        if (target) router.visit(target.url ?? docsSpaceUrl(target));
                                    }}
                                >
                                    <SelectTrigger
                                        className="h-9 w-44 text-xs"
                                        aria-label={t('docs.spaces.switcherLabel')}
                                        data-testid="docs-index-space-switcher"
                                    >
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {spaces.map((s) => (
                                            <SelectItem key={s.id} value={s.key}>
                                                {(s.icon_emoji ?? '📚') + ' ' + s.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            )}
                            {!isGuest && !isProject && (
                                <Button
                                    type="button"
                                    variant="outline"
                                    onClick={() => setSpaceModalState({ open: true, mode: 'create' })}
                                    data-testid="docs-create-space-btn"
                                >
                                    <Plus className="h-4 w-4" />
                                    {t('docs.spaces.createSpace')}
                                </Button>
                            )}
                            {canAdminSpace && !isGuest && (
                                <Button
                                    type="button"
                                    variant="outline"
                                    onClick={() => setSpaceModalState({ open: true, mode: 'manage' })}
                                    data-testid="docs-space-settings-btn"
                                >
                                    <Settings className="h-4 w-4" />
                                    {t('docs.spaces.manageSpace')}
                                </Button>
                            )}
                            {!isProject && !isGuest && (
                                <Button asChild variant="outline" data-testid="docs-index-trash-link">
                                    <Link
                                        href={
                                            space.key
                                                ? `/docs/trash?space=${encodeURIComponent(space.key)}`
                                                : '/docs/trash'
                                        }
                                    >
                                        <Trash2 className="h-4 w-4" />
                                        {t('docs.tree.workspaceTrash')}
                                    </Link>
                                </Button>
                            )}
                            {!isGuest && docs.aiEnabled !== false && (
                                <Button
                                    type="button"
                                    variant="outline"
                                    onClick={() => setAiDrawerOpen(true)}
                                    data-testid="docs-index-ai-trigger"
                                >
                                    <Sparkles className="h-4 w-4 text-[var(--accent-fg)]" />
                                    {t('docs.ai.openButton')}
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

                    {/* Discovery & Navigation Strip */}
                    {!isGuest && (
                        <div className="flex flex-wrap items-center justify-between gap-2">
                            <Tabs
                                value={activeTab}
                                onValueChange={(v) => setActiveTab(v as typeof activeTab)}
                                className="w-full"
                            >
                                <div className="flex flex-wrap items-center justify-between gap-3">
                                    <TabsList>
                                        <TabsTrigger value="overview" data-testid="docs-tab-overview">
                                            <Home className="mr-1.5 h-3.5 w-3.5" />
                                            {t('docs.spaces.overviewTab')}
                                        </TabsTrigger>
                                        <TabsTrigger value="blog" data-testid="docs-tab-blog">
                                            <Newspaper className="mr-1.5 h-3.5 w-3.5" />
                                            {t('docs.spaces.blogTab')}
                                            {blogPosts.length > 0 && (
                                                <span className="ml-1.5 rounded-full bg-[var(--bg-subtle)] px-1.5 py-0.2 text-[10px] font-semibold">
                                                    {blogPosts.length}
                                                </span>
                                            )}
                                        </TabsTrigger>
                                        <TabsTrigger value="search" data-testid="docs-tab-search">
                                            <Search className="mr-1.5 h-3.5 w-3.5" />
                                            {t('docs.spaces.searchTab')}
                                        </TabsTrigger>
                                    </TabsList>

                                    <div className="flex items-center gap-2">
                                        <Button asChild variant="ghost" size="sm" data-testid="docs-labels-dir-link">
                                            <Link href="/docs/labels">
                                                <Tag className="h-3.5 w-3.5" />
                                                {t('docs.spaces.labelsDirectory')}
                                            </Link>
                                        </Button>
                                        <Button asChild variant="ghost" size="sm" data-testid="docs-analytics-link">
                                            <Link href={docsAnalyticsUrl(space)}>
                                                <BarChart2 className="h-3.5 w-3.5" />
                                                {t('docs.spaces.analyticsLink')}
                                            </Link>
                                        </Button>
                                    </div>
                                </div>

                                <TabsContent value="overview" className="mt-5 space-y-8">
                                    {/* Space Home / Custom Links card */}
                                    {(homePageItem || (space.sidebar_links && space.sidebar_links.length > 0)) && (
                                        <section className="rounded-xl border border-[var(--border-default)] bg-[var(--bg-elevated)] p-4 shadow-2xs">
                                            <div className="flex flex-wrap items-center justify-between gap-3">
                                                <div className="space-y-1">
                                                    <span className="text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                                        {t('docs.spaces.homeOverviewTitle')}
                                                    </span>
                                                    {homePageItem && (
                                                        <h2 className="flex items-center gap-2 text-base font-semibold text-[var(--text-primary)]">
                                                            <span>{homePageItem.icon_emoji ?? '🏠'}</span>
                                                            <span>{homePageItem.title || t('docs.untitled')}</span>
                                                        </h2>
                                                    )}
                                                </div>
                                                {homePageItem && (
                                                    <Button asChild size="sm" variant="outline">
                                                        <Link href={homePageItem.url}>
                                                            {t('docs.spaces.openHomePage')}
                                                        </Link>
                                                    </Button>
                                                )}
                                            </div>
                                            {space.sidebar_links && space.sidebar_links.length > 0 && (
                                                <div className="mt-3 flex flex-wrap items-center gap-2 border-t border-[var(--border-subtle)] pt-3">
                                                    <span className="text-xs font-medium text-[var(--text-muted)]">
                                                        {t('docs.spaces.pinnedLinks')}:
                                                    </span>
                                                    {space.sidebar_links.map((slink) => (
                                                        <a
                                                            key={slink.id}
                                                            href={slink.url}
                                                            target={slink.url.startsWith('http') ? '_blank' : undefined}
                                                            rel={
                                                                slink.url.startsWith('http')
                                                                    ? 'noopener noreferrer'
                                                                    : undefined
                                                            }
                                                            className="inline-flex items-center gap-1 rounded-full border border-[var(--border-default)] bg-[var(--bg-surface)] px-2.5 py-1 text-xs font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
                                                        >
                                                            <ExternalLink className="h-3 w-3 text-[var(--accent-fg)]" />
                                                            <span>{slink.label}</span>
                                                        </a>
                                                    ))}
                                                </div>
                                            )}
                                        </section>
                                    )}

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
                                                <Button
                                                    type="button"
                                                    variant="link"
                                                    size="sm"
                                                    onClick={() => setGalleryOpen(true)}
                                                >
                                                    {t('docs.templates.browseAll')}
                                                </Button>
                                            </div>
                                            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-4">
                                                {templates.slice(0, 8).map((tp) => (
                                                    <TemplateCard
                                                        key={tp.id}
                                                        template={tp}
                                                        disabled={creating}
                                                        onSelect={() => handleTemplateSelect(tp)}
                                                    />
                                                ))}
                                            </div>
                                        </section>
                                    )}
                                </TabsContent>

                                <TabsContent value="blog" className="mt-5 space-y-4">
                                    <div className="flex flex-wrap items-center justify-between gap-2">
                                        <div>
                                            <h2 className="text-base font-semibold text-[var(--text-primary)]">
                                                {t('docs.blog.title')}
                                            </h2>
                                            <p className="text-xs text-[var(--text-secondary)]">
                                                {t('docs.blog.subtitle')}
                                            </p>
                                        </div>
                                        {canCreate && (
                                            <Button
                                                type="button"
                                                size="sm"
                                                disabled={creating}
                                                onClick={() => void createPage({ contentType: 'blog_post' })}
                                                data-testid="docs-new-blog-post-btn"
                                            >
                                                <Plus className="h-3.5 w-3.5" />
                                                {t('docs.blog.newPost')}
                                            </Button>
                                        )}
                                    </div>

                                    {blogPosts.length === 0 ? (
                                        <div className="flex flex-col items-center gap-3 rounded-lg border border-dashed border-[var(--border-default)] px-6 py-10 text-center">
                                            <Newspaper className="h-8 w-8 text-[var(--text-muted)]" />
                                            <p className="text-sm font-medium text-[var(--text-primary)]">
                                                {t('docs.blog.emptyTitle')}
                                            </p>
                                            <p className="max-w-md text-xs text-[var(--text-secondary)]">
                                                {t('docs.blog.emptyDesc')}
                                            </p>
                                        </div>
                                    ) : (
                                        <div className="space-y-3" data-testid="docs-blog-feed">
                                            {blogPosts.map((post) => (
                                                <Link
                                                    key={post.id}
                                                    href={post.url}
                                                    className="flex items-start justify-between gap-4 rounded-xl border border-[var(--border-default)] bg-[var(--bg-elevated)] p-4 transition-shadow hover:shadow-[var(--shadow-md)]"
                                                >
                                                    <div className="flex min-w-0 items-start gap-3">
                                                        <span className="text-2xl leading-none">
                                                            {post.icon_emoji ?? '📣'}
                                                        </span>
                                                        <div className="min-w-0 space-y-1">
                                                            <div className="flex flex-wrap items-center gap-2">
                                                                <span className="font-semibold text-[var(--text-primary)]">
                                                                    {post.title || t('docs.untitled')}
                                                                </span>
                                                                <Badge variant="primary" className="text-[10px]">
                                                                    {t('docs.blog.badge')}
                                                                </Badge>
                                                                <VerificationStatusBadge
                                                                    status={post.verification_status}
                                                                />
                                                                <ApprovalStatusBadge status={post.approval_status} />
                                                            </div>
                                                            <p className="text-xs text-[var(--text-muted)]">
                                                                {t('docs.blog.publishedAt', {
                                                                    date: new Date(
                                                                        post.published_at ?? post.updated_at,
                                                                    ).toLocaleDateString(
                                                                        locale === 'vi' ? 'vi-VN' : 'en-US',
                                                                        { dateStyle: 'medium' },
                                                                    ),
                                                                })}
                                                            </p>
                                                        </div>
                                                    </div>
                                                </Link>
                                            ))}
                                        </div>
                                    )}
                                </TabsContent>

                                <TabsContent value="search" className="mt-5">
                                    <DocsSearchFilterBar spaces={spaces} defaultSpaceKey={space.key ?? null} />
                                </TabsContent>
                            </Tabs>
                        </div>
                    )}

                    {/* Guest simplified overview */}
                    {isGuest && (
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
                                </div>
                            ) : (
                                <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3">
                                    {recent.map((p) => (
                                        <PageCard key={p.id} page={p} />
                                    ))}
                                </div>
                            )}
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
                onUseTemplate={(tp, templateInputs, customTitle) =>
                    void createPage({ templateId: tp.id, templateInputs, title: customTitle })
                }
            />

            <TemplateVariablesDialog
                template={pendingVarTemplate}
                creating={creating}
                onClose={() => setPendingVarTemplate(null)}
                onConfirm={(tp, inputs, customTitle) => {
                    setPendingVarTemplate(null);
                    void createPage({ templateId: tp.id, templateInputs: inputs, title: customTitle });
                }}
            />

            <PageImportModal
                open={importOpen}
                onOpenChange={setImportOpen}
                space={space}
                spaceId={space.id}
                spaceKey={space.key}
                tree={tree}
            />

            <SpaceSettingsModal
                open={spaceModalState.open}
                onOpenChange={(open) => setSpaceModalState((prev) => ({ ...prev, open }))}
                mode={spaceModalState.mode}
                space={space}
                tree={tree}
            />

            {!isGuest && aiDrawerOpen && (
                <Suspense fallback={null}>
                    <DocsAiAssistantDrawer
                        open={aiDrawerOpen}
                        onOpenChange={setAiDrawerOpen}
                        aiEnabled={docs.aiEnabled !== false}
                        spaceId={space.id ?? null}
                        projectId={docs.project?.id ?? space.project?.id ?? null}
                    />
                </Suspense>
            )}
        </DocsLayout>
    );
}
