import { usePage } from '@inertiajs/react';
import { type ReactNode, useEffect, useState } from 'react';
import { AiEnabledContext } from '@/components/editor/extensions/DocEditorContext';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { DocsSpace, PageContentType, PageSpaceDto, PageTreeItem } from '@/types/docs';
import type { SharedPageProps } from '@/types/auth';
import type { Project } from '@/types/org';
import { PageTreeSidebar } from './PageTreeSidebar';
import { showUnsentDropped } from './unsentDroppedToast';

export function DocsLayout({
    space,
    spaces = [],
    project,
    tree,
    activePageId = null,
    aiEnabled = true,
    canCreate,
    canAdminSpace = false,
    onCreatePage,
    onOpenSpaceSettings,
    onCreateSpace,
    children,
}: {
    space: DocsSpace;
    spaces?: PageSpaceDto[];
    project?: Project | null;
    tree: PageTreeItem[];
    activePageId?: number | null;
    aiEnabled?: boolean;
    canCreate: boolean;
    canAdminSpace?: boolean;
    onCreatePage: (
        parentId: number | null,
        options?: { contentType?: PageContentType; title?: string; externalUrl?: string },
    ) => void;
    onOpenSpaceSettings?: () => void;
    onCreateSpace?: () => void;
    children: ReactNode;
}) {
    const { t } = useTranslation();
    const [showTree, setShowTree] = useState(false);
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

    const docsWorkspace = (
        <div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden bg-[var(--bg-canvas)] md:flex-row">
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
                className={showTree ? 'flex shrink-0 flex-col md:h-full' : 'hidden md:flex md:h-full md:shrink-0'}
            >
                <PageTreeSidebar
                    space={space}
                    spaces={spaces}
                    tree={tree}
                    activePageId={activePageId}
                    canCreate={canCreate}
                    canAdminSpace={canAdminSpace}
                    onCreatePage={onCreatePage}
                    onOpenSpaceSettings={onOpenSpaceSettings}
                    onCreateSpace={onCreateSpace}
                />
            </div>
            <div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
                <AiEnabledContext.Provider value={aiEnabled}>{children}</AiEnabledContext.Provider>
            </div>
        </div>
    );

    if (space.scope === 'project' && resolvedProject) {
        return (
            <ProjectLayout project={resolvedProject} tabs wide fitViewport flush activeTab="docs">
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
