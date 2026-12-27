import { usePage } from '@inertiajs/react';
import { ChevronRight } from 'lucide-react';
import { type ReactNode, useEffect, useState } from 'react';
import { AiEnabledContext } from '@/components/editor/extensions/DocEditorContext';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import { cn } from '@/lib/utils';
import type { DocsSpace, PageContentType, PageSpaceDto, PageTreeItem } from '@/types/docs';
import type { BlogTreePost } from '@/lib/blogTree';
import type { SharedPageProps } from '@/types/auth';
import type { Project } from '@/types/org';
import { PageTreeSidebar } from './PageTreeSidebar';
import { showUnsentDropped } from './unsentDroppedToast';

const TREE_HIDDEN_KEY = 'compasify.docs.tree.hidden';

function storedTreeHidden() {
    try {
        return localStorage.getItem(TREE_HIDDEN_KEY) === 'true';
    } catch {
        return false;
    }
}

export function DocsLayout({
    space,
    spaces = [],
    project,
    tree,
    activePageId = null,
    openBlogPost = null,
    aiEnabled = true,
    isDesign = false,
    canCreate,
    canAdminSpace = false,
    onCreatePage,
    onOpenSpaceSettings,
    children,
}: {
    space: DocsSpace;
    spaces?: PageSpaceDto[];
    project?: Project | null;
    tree: PageTreeItem[];
    activePageId?: number | null;
    openBlogPost?: BlogTreePost | null;
    aiEnabled?: boolean;
    /** Designs are found under their own menu, so the tree of documents stays away. */
    isDesign?: boolean;
    canCreate: boolean;
    canAdminSpace?: boolean;
    onCreatePage: (
        parentId: number | null,
        options?: { contentType?: PageContentType; title?: string; externalUrl?: string },
    ) => void;
    onOpenSpaceSettings?: () => void;
    children: ReactNode;
}) {
    const { t } = useTranslation();
    /** Phones show the tree on demand; wider screens show it unless the reader hid it. */
    const [showTree, setShowTree] = useState(false);
    const [treeHidden, setTreeHidden] = useState(storedTreeHidden);
    const hideTree = (hidden: boolean) => {
        setTreeHidden(hidden);
        try {
            localStorage.setItem(TREE_HIDDEN_KEY, String(hidden));
        } catch {
            // Without storage the choice lasts until the next page.
        }
    };
    const userId = usePage<SharedPageProps>().props.auth?.user?.id ?? null;

    useEffect(() => {
        if (!userId) return;
        void import('@/components/editor/collab/unsentEditsDelivery').then(({ resumeUnsentEdits }) =>
            resumeUnsentEdits(userId, activePageId ? `/docs/${activePageId}/collab/delta` : null, (text) =>
                showUnsentDropped(t, text),
            ),
        );
    }, [userId, activePageId, t]);

    const resolvedProject = project ?? null;
    const sidebarProject =
        resolvedProject ?? (space.scope === 'project' && space.project ? (space.project as unknown as Project) : null);

    const docsWorkspace = isDesign ? (
        <div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden bg-[var(--bg-canvas)]">
            <AiEnabledContext.Provider value={aiEnabled}>{children}</AiEnabledContext.Provider>
        </div>
    ) : (
        <div className="relative flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden bg-[var(--bg-canvas)] md:flex-row">
            <div
                className="border-b border-[var(--border-default)] bg-[var(--bg-surface)] px-3 py-2 md:hidden"
                data-print-hidden
            >
                <Button
                    size="sm"
                    type="button"
                    variant="outline"
                    aria-expanded={showTree}
                    aria-controls="docs-layout-tree"
                    onClick={() => setShowTree(!showTree)}
                >
                    {t('docs.tree.navigation')}
                </Button>
            </div>
            <div
                id="docs-layout-tree"
                className={cn(
                    'shrink-0 flex-col md:h-full',
                    showTree ? 'flex' : 'hidden',
                    treeHidden ? 'md:hidden' : 'md:flex',
                )}
            >
                <PageTreeSidebar
                    space={space}
                    spaces={spaces}
                    tree={tree}
                    activePageId={activePageId}
                    openBlogPost={openBlogPost}
                    canCreate={canCreate}
                    canAdminSpace={canAdminSpace}
                    onCreatePage={onCreatePage}
                    onOpenSpaceSettings={onOpenSpaceSettings}
                    onHide={() => hideTree(true)}
                />
            </div>
            {treeHidden && (
                <button
                    type="button"
                    title={t('docs.tree.show')}
                    aria-label={t('docs.tree.show')}
                    aria-controls="docs-layout-tree"
                    aria-expanded={false}
                    onClick={() => hideTree(false)}
                    className="absolute top-1/2 left-0 z-20 hidden h-14 w-5 -translate-y-1/2 cursor-pointer items-center justify-center rounded-r-md border border-l-0 border-[var(--border-default)] bg-[var(--bg-elevated)] text-[var(--text-secondary)] shadow-sm hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] md:flex"
                    data-testid="docs-tree-show"
                    data-print-hidden
                >
                    <ChevronRight className="h-4 w-4" />
                </button>
            )}
            <div
                className="group/docs flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden"
                data-tree-hidden={treeHidden || undefined}
            >
                <AiEnabledContext.Provider value={aiEnabled}>{children}</AiEnabledContext.Provider>
            </div>
        </div>
    );

    if (space.scope === 'project' && resolvedProject) {
        return (
            <ProjectLayout
                project={resolvedProject}
                tabs
                wide
                fitViewport
                flush
                activeTab={isDesign ? 'designs' : 'docs'}
            >
                {docsWorkspace}
            </ProjectLayout>
        );
    }

    return (
        <AppShell fullBleed="viewport" sidebarProject={sidebarProject}>
            {docsWorkspace}
        </AppShell>
    );
}
