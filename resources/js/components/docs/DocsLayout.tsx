import { type ReactNode, useState } from 'react';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import type { DocsSpace, PageSpaceDto, PageTreeItem } from '@/types/docs';
import type { Project } from '@/types/org';
import { PageTreeSidebar } from './PageTreeSidebar';

export function DocsLayout({
    space,
    spaces = [],
    project,
    tree,
    activePageId = null,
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
    canCreate: boolean;
    canAdminSpace?: boolean;
    onCreatePage: (parentId: number | null) => void;
    onOpenSpaceSettings?: () => void;
    onCreateSpace?: () => void;
    children: ReactNode;
}) {
    const { t } = useTranslation();
    const [showTree, setShowTree] = useState(false);
    const sidebarProject =
        project ?? (space.scope === 'project' && space.project ? (space.project as unknown as Project) : null);

    return (
        <AppShell fullBleed sidebarProject={sidebarProject}>
            <div className="flex min-w-0 flex-1 flex-col md:flex-row">
                <div className="border-b border-[var(--border-default)] p-2 md:hidden" data-print-hidden>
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
                <div id="docs-layout-tree" className={showTree ? 'contents' : 'hidden md:contents'}>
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
                <div className="flex min-w-0 flex-1">{children}</div>
            </div>
        </AppShell>
    );
}
