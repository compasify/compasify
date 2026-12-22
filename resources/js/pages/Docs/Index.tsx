import { Head, Link, router, usePage } from '@inertiajs/react';
import {
    BadgeCheck,
    BarChart2,
    BookOpen,
    Clock,
    ExternalLink,
    EyeOff,
    Home,
    LayoutTemplate,
    Lock,
    MoreHorizontal,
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
import { PageTypeIcon } from '@/components/docs/PageTypeIcon';
import { SpaceSettingsModal } from '@/components/docs/SpaceSettingsModal';
import { TemplateCard, TemplateGalleryModal, TemplateVariablesDialog } from '@/components/docs/TemplateGalleryModal';
import { useCreatePage } from '@/components/docs/useCreatePage';
import { EmptyState } from '@/components/empty/EmptyState';
import { Skeleton } from '@/components/ui/skeleton';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';

const DocsAiAssistantDrawer = lazy(() =>
    import('@/components/docs/DocsAiAssistantDrawer').then((m) => ({ default: m.DocsAiAssistantDrawer })),
);
const DocumentEditor = lazy(() =>
    import('@/components/editor/DocumentEditor').then((m) => ({ default: m.DocumentEditor })),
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
            className="flex flex-col gap-2 rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-3 transition-all hover:border-[var(--border-strong)] hover:shadow-[var(--shadow-md)]"
        >
            <div className="flex items-center gap-2.5">
                <span className="flex h-7 w-7 shrink-0 items-center justify-center rounded-md bg-[var(--bg-subtle)] text-base leading-none">
                    <PageTypeIcon
                        iconEmoji={page.icon_emoji}
                        contentType={page.content_type}
                        className="h-4 w-4"
                        emojiClassName="text-base leading-none"
                    />
                </span>
                <span className="min-w-0 flex-1 truncate text-sm font-semibold text-[var(--text-primary)]">
                    {page.title || t('docs.untitled')}
                </span>
                {page.verification_status === 'verified' && (
                    <BadgeCheck className="h-3.5 w-3.5 shrink-0 text-[var(--status-done-fg)]" />
                )}
                {page.is_favorite && <Star className="h-3.5 w-3.5 shrink-0 fill-amber-400 text-amber-400" />}
            </div>
            <div className="flex items-center gap-2 text-[11px] text-[var(--text-muted)]">
                <Clock className="h-3 w-3 shrink-0" />
                <span className="truncate">
                    {t('docs.updatedAt', {
                        date: new Date(page.updated_at).toLocaleString(locale === 'vi' ? 'vi-VN' : 'en-US', {
                            dateStyle: 'medium',
                            timeStyle: 'short',
                        }),
                    })}
                </span>
                {page.access === 'private' && <EyeOff className="ml-auto h-3 w-3 shrink-0" />}
                {page.is_locked && <Lock className="h-3 w-3 shrink-0" />}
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
    const homePage = docs.homePage ?? null;
    const homePageItem = useMemo(
        () => (space.home_page_id ? (tree.find((p) => p.id === space.home_page_id) ?? null) : null),
        [space.home_page_id, tree],
    );

    const handleCreateSpaceHome = () => {
        const homeTitle = `${space.name ?? title} Home`;
        void createPage({
            title: homeTitle,
            iconEmoji: '🏠',
            setAsSpaceHome: true,
            contentJson: {
                type: 'doc',
                content: [
                    {
                        type: 'heading',
                        attrs: { level: 2 },
                        content: [{ type: 'text', text: t('docs.spaces.homeWelcomeHeading') }],
                    },
                    {
                        type: 'paragraph',
                        content: [{ type: 'text', text: t('docs.spaces.homeWelcomeBody') }],
                    },
                ],
            },
        });
    };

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

    const hasAiAction = !isGuest && docs.aiEnabled !== false;
    const hasSpaceActions = (canAdminSpace && !isGuest) || (!isProject && !isGuest);
    const hasMoreActions = canCreate || hasAiAction || hasSpaceActions;

    const headerActions = (
        <div className="flex flex-wrap items-center gap-1.5">
            {spaces.length > 1 && (
                <Select
                    value={space.key ?? (space.id ? String(space.id) : 'WORKSPACE')}
                    onValueChange={(val) => {
                        const target = spaces.find((s) => s.key === val || String(s.id) === val);
                        if (target) router.visit(target.url ?? docsSpaceUrl(target));
                    }}
                >
                    <SelectTrigger
                        className="h-8 w-44 text-xs"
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
            {canCreate && (
                <>
                    <Button
                        type="button"
                        size="sm"
                        variant="outline"
                        onClick={() => setGalleryOpen(true)}
                        data-testid="docs-open-templates"
                    >
                        <LayoutTemplate className="h-3.5 w-3.5" />
                        {t('docs.templates.fromTemplate')}
                    </Button>
                    <Button
                        type="button"
                        size="sm"
                        disabled={creating}
                        onClick={() => void createPage()}
                        data-testid="docs-create-page"
                    >
                        <Plus className="h-3.5 w-3.5" />
                        {t('docs.newPage')}
                    </Button>
                </>
            )}
            {hasMoreActions && (
                <DropdownMenu>
                    <DropdownMenuTrigger asChild>
                        <Button
                            type="button"
                            size="icon"
                            variant="outline"
                            className="h-8 w-8"
                            aria-label={t('docs.header.more')}
                            data-testid="docs-index-more-menu"
                        >
                            <MoreHorizontal className="h-4 w-4" />
                        </Button>
                    </DropdownMenuTrigger>
                    <DropdownMenuContent align="end" className="w-52">
                        {canCreate && (
                            <DropdownMenuItem onSelect={() => setImportOpen(true)} data-testid="docs-import-button">
                                <Upload className="h-3.5 w-3.5" />
                                {t('docs.header.importDocs')}
                            </DropdownMenuItem>
                        )}
                        {hasAiAction && (
                            <DropdownMenuItem
                                onSelect={() => setAiDrawerOpen(true)}
                                data-testid="docs-index-ai-trigger"
                            >
                                <Sparkles className="h-3.5 w-3.5 text-[var(--accent-fg)]" />
                                {t('docs.ai.openButton')}
                            </DropdownMenuItem>
                        )}
                        {(canCreate || hasAiAction) && hasSpaceActions && <DropdownMenuSeparator />}
                        {canAdminSpace && !isGuest && (
                            <DropdownMenuItem
                                onSelect={() => setSpaceModalState({ open: true, mode: 'manage' })}
                                data-testid="docs-space-settings-btn"
                            >
                                <Settings className="h-3.5 w-3.5" />
                                {t('docs.spaces.manageSpace')}
                            </DropdownMenuItem>
                        )}
                        {!isProject && !isGuest && (
                            <DropdownMenuItem
                                onSelect={() => setSpaceModalState({ open: true, mode: 'create' })}
                                data-testid="docs-create-space-btn"
                            >
                                <Plus className="h-3.5 w-3.5" />
                                {t('docs.spaces.createSpace')}
                            </DropdownMenuItem>
                        )}
                        {!isProject && !isGuest && (
                            <DropdownMenuItem asChild data-testid="docs-index-trash-link">
                                <Link
                                    href={
                                        space.key ? `/docs/trash?space=${encodeURIComponent(space.key)}` : '/docs/trash'
                                    }
                                >
                                    <Trash2 className="h-3.5 w-3.5" />
                                    {t('docs.tree.workspaceTrash')}
                                </Link>
                            </DropdownMenuItem>
                        )}
                    </DropdownMenuContent>
                </DropdownMenu>
            )}
        </div>
    );

    return (
        <DocsLayout
            space={space}
            spaces={spaces}
            project={docs.project ?? null}
            tree={tree}
            canCreate={canCreate}
            canAdminSpace={canAdminSpace}
            onCreatePage={(parentId, opts) => void createPage({ parentId, ...opts })}
            onOpenSpaceSettings={() => setSpaceModalState({ open: true, mode: 'manage' })}
            onCreateSpace={() => setSpaceModalState({ open: true, mode: 'create' })}
        >
            <Head title={title} />
            <main
                className="min-h-0 min-w-0 flex-1 overflow-y-auto px-4 py-5 sm:px-6 scrollbar-thin"
                data-testid="docs-index"
            >
                <div className="mx-auto max-w-5xl space-y-5">
                    {/* Header */}
                    {isProject ? (
                        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-3">
                            <div className="flex min-w-0 flex-wrap items-center gap-2">
                                {space.key && (
                                    <Badge variant="outline" className="font-mono text-[11px]">
                                        {space.key}
                                    </Badge>
                                )}
                                <p className="min-w-0 truncate text-xs text-[var(--text-secondary)]">
                                    {space.description || t('docs.index.projectSubtitle')}
                                </p>
                            </div>
                            {headerActions}
                        </div>
                    ) : (
                        <div className="flex flex-wrap items-center justify-between gap-3">
                            <div className="flex min-w-0 items-center gap-3">
                                <span className="flex h-10 w-10 shrink-0 items-center justify-center rounded-lg bg-[var(--accent-subtle)] text-xl">
                                    {space.icon_emoji ?? <BookOpen className="h-5 w-5 text-[var(--accent-fg)]" />}
                                </span>
                                <div className="min-w-0">
                                    <div className="flex flex-wrap items-center gap-2">
                                        <h1 className="truncate text-xl font-semibold tracking-tight text-[var(--text-primary)]">
                                            {title}
                                        </h1>
                                        {space.key && (
                                            <Badge variant="outline" className="font-mono text-[11px]">
                                                {space.key}
                                            </Badge>
                                        )}
                                    </div>
                                    <p className="truncate text-xs text-[var(--text-secondary)]">
                                        {space.description || t('docs.index.workspaceSubtitle')}
                                    </p>
                                </div>
                            </div>
                            {headerActions}
                        </div>
                    )}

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
                                        <TabsTrigger value="blog" data-testid="docs-tab-blog" className="group">
                                            <Newspaper className="mr-1.5 h-3.5 w-3.5" />
                                            {t('docs.spaces.blogTab')}
                                            {blogPosts.length > 0 && (
                                                <span className="ml-1.5 rounded-full bg-[var(--bg-subtle)] px-1.5 py-0.5 text-[10px] font-semibold tabular-nums group-data-[state=active]:bg-[var(--accent-subtle)] group-data-[state=active]:text-[var(--accent-fg)]">
                                                    {blogPosts.length}
                                                </span>
                                            )}
                                        </TabsTrigger>
                                        <TabsTrigger value="search" data-testid="docs-tab-search">
                                            <Search className="mr-1.5 h-3.5 w-3.5" />
                                            {t('docs.spaces.searchTab')}
                                        </TabsTrigger>
                                    </TabsList>

                                    <div className="flex items-center gap-1">
                                        <Button
                                            asChild
                                            variant="ghost"
                                            size="sm"
                                            className="text-xs text-[var(--text-secondary)]"
                                            data-testid="docs-labels-dir-link"
                                        >
                                            <Link href="/docs/labels">
                                                <Tag className="h-3.5 w-3.5" />
                                                {t('docs.spaces.labelsDirectory')}
                                            </Link>
                                        </Button>
                                        <Button
                                            asChild
                                            variant="ghost"
                                            size="sm"
                                            className="text-xs text-[var(--text-secondary)]"
                                            data-testid="docs-analytics-link"
                                        >
                                            <Link href={docsAnalyticsUrl(space)}>
                                                <BarChart2 className="h-3.5 w-3.5" />
                                                {t('docs.spaces.analyticsLink')}
                                            </Link>
                                        </Button>
                                    </div>
                                </div>

                                <TabsContent value="overview" className="mt-5 space-y-8">
                                    {/* Space Home wiki content / setup banner / custom links */}
                                    {homePage ? (
                                        <section
                                            className="rounded-xl border border-[var(--border-default)] bg-[var(--bg-elevated)] shadow-2xs"
                                            data-testid="docs-space-home"
                                        >
                                            <div className="flex flex-wrap items-center justify-between gap-3 border-b border-[var(--border-subtle)] px-5 py-3.5">
                                                <div className="min-w-0 space-y-0.5">
                                                    <span className="text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                                        {t('docs.spaces.homeOverviewTitle')}
                                                    </span>
                                                    <h2 className="flex items-center gap-2 truncate text-lg font-semibold text-[var(--text-primary)]">
                                                        <span>{homePage.icon_emoji ?? '🏠'}</span>
                                                        <span className="truncate">
                                                            {homePage.title || t('docs.untitled')}
                                                        </span>
                                                    </h2>
                                                </div>
                                                <Button asChild size="sm" variant="outline">
                                                    <Link
                                                        href={`${homePage.url}${homePage.url.includes('?') ? '&' : '?'}edit=1`}
                                                        data-testid="docs-edit-home-page"
                                                    >
                                                        {t('docs.spaces.editHomePage')}
                                                    </Link>
                                                </Button>
                                            </div>
                                            <div className="px-5 py-4">
                                                <Suspense
                                                    fallback={
                                                        <div className="space-y-2">
                                                            <Skeleton className="h-5 w-48" />
                                                            <Skeleton className="h-20 w-full" />
                                                        </div>
                                                    }
                                                >
                                                    <DocumentEditor
                                                        pageId={homePage.id}
                                                        initialContent={homePage.content_json}
                                                        editable={false}
                                                        pages={tree}
                                                        canComment={false}
                                                        canCreateIssue={false}
                                                        spaceId={space.id}
                                                        pageTitle={homePage.title}
                                                        collabPlugins={null}
                                                        onChange={() => {}}
                                                    />
                                                </Suspense>
                                            </div>
                                            {space.sidebar_links && space.sidebar_links.length > 0 && (
                                                <div className="flex flex-wrap items-center gap-2 border-t border-[var(--border-subtle)] px-5 py-3">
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
                                    ) : homePageItem || (space.sidebar_links && space.sidebar_links.length > 0) ? (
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
                                    ) : (
                                        canCreate && (
                                            <section
                                                className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-dashed border-[var(--border-strong)] bg-[var(--bg-elevated)]/60 px-4 py-3.5"
                                                data-testid="docs-setup-home-banner"
                                            >
                                                <div className="flex min-w-0 items-center gap-3">
                                                    <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-[var(--accent-subtle)] text-[var(--accent-fg)]">
                                                        <Home className="h-4 w-4" />
                                                    </span>
                                                    <div className="min-w-0">
                                                        <p className="text-sm font-medium text-[var(--text-primary)]">
                                                            {t('docs.spaces.homeOverviewTitle')}
                                                        </p>
                                                        <p className="truncate text-xs text-[var(--text-secondary)]">
                                                            {t('docs.spaces.createHomePageDesc')}
                                                        </p>
                                                    </div>
                                                </div>
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant="outline"
                                                    disabled={creating}
                                                    onClick={handleCreateSpaceHome}
                                                    data-testid="docs-create-home-page"
                                                >
                                                    <Plus className="h-3.5 w-3.5" />
                                                    {t('docs.spaces.createHomePage')}
                                                </Button>
                                            </section>
                                        )
                                    )}

                                    <section className="space-y-3">
                                        <h2 className="flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                            <Clock className="h-3.5 w-3.5" />
                                            {t('docs.index.recent')}
                                        </h2>
                                        {recent.length === 0 ? (
                                            <EmptyState
                                                variant="generic"
                                                title={t('docs.index.emptyTitle')}
                                                description={t('docs.index.emptyDesc')}
                                                actionLabel={canCreate ? t('docs.newPage') : undefined}
                                                onAction={canCreate ? () => void createPage() : undefined}
                                            />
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
                                            <h2 className="flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                                <Star className="h-3.5 w-3.5" />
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
                                                <h2 className="flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                                    <LayoutTemplate className="h-3.5 w-3.5" />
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
                                        <EmptyState
                                            variant="generic"
                                            title={t('docs.blog.emptyTitle')}
                                            description={t('docs.blog.emptyDesc')}
                                            actionLabel={canCreate ? t('docs.blog.newPost') : undefined}
                                            onAction={
                                                canCreate
                                                    ? () => void createPage({ contentType: 'blog_post' })
                                                    : undefined
                                            }
                                        />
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
                            <h2 className="flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                <Clock className="h-3.5 w-3.5" />
                                {t('docs.index.recent')}
                            </h2>
                            {recent.length === 0 ? (
                                <EmptyState
                                    variant="generic"
                                    title={t('docs.index.emptyTitle')}
                                    description={t('docs.index.emptyDesc')}
                                />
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
