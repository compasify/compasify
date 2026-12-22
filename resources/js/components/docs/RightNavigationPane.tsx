import { X } from 'lucide-react';
import type { ReactNode } from 'react';
import { Button } from '@/components/ui/button';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { useTranslation } from '@/i18n';

export type PaneTab = 'outline' | 'info' | 'assets' | 'versions';
export const PANE_TABS: PaneTab[] = ['outline', 'info', 'assets', 'versions'];

const tabTriggerClass =
    'relative flex h-full shrink-0 cursor-pointer items-center justify-center whitespace-nowrap rounded-none border-b-2 border-transparent bg-transparent px-2.5 text-xs font-medium text-[var(--text-secondary)] shadow-none transition-colors hover:text-[var(--text-primary)] data-[state=active]:border-[var(--accent-primary)] data-[state=active]:bg-transparent data-[state=active]:text-[var(--accent-fg)] data-[state=active]:shadow-none';

export function RightNavigationPane({
    tab,
    onTabChange,
    onClose,
    outline,
    info,
    assets,
    versions,
}: {
    tab: PaneTab;
    onTabChange: (tab: PaneTab) => void;
    onClose: () => void;
    outline: ReactNode;
    info: ReactNode;
    assets: ReactNode;
    versions: ReactNode;
}) {
    const { t } = useTranslation();
    return (
        <aside
            data-testid="doc-right-pane"
            data-print-hidden
            className="flex h-full w-80 shrink-0 flex-col border-l border-[var(--border-default)] bg-[var(--bg-elevated)] max-lg:fixed max-lg:top-14 max-lg:right-0 max-lg:bottom-0 max-lg:z-30 max-lg:shadow-[var(--shadow-lg)]"
        >
            <Tabs value={tab} onValueChange={(v) => onTabChange(v as PaneTab)} className="flex min-h-0 flex-1 flex-col">
                <div className="flex h-11 shrink-0 items-center justify-between gap-1 border-b border-[var(--border-subtle)] px-2">
                    <TabsList className="flex h-full min-w-0 flex-1 items-stretch justify-start gap-0.5 rounded-none border-0 bg-transparent p-0">
                        <TabsTrigger value="outline" className={tabTriggerClass} data-testid="pane-tab-outline">
                            {t('docs.pane.outline')}
                        </TabsTrigger>
                        <TabsTrigger value="info" className={tabTriggerClass} data-testid="pane-tab-info">
                            {t('docs.pane.info')}
                        </TabsTrigger>
                        <TabsTrigger value="assets" className={tabTriggerClass} data-testid="pane-tab-assets">
                            {t('docs.pane.assets')}
                        </TabsTrigger>
                        <TabsTrigger value="versions" className={tabTriggerClass} data-testid="pane-tab-versions">
                            {t('docs.pane.versions')}
                        </TabsTrigger>
                    </TabsList>
                    <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        className="h-7 w-7 shrink-0 text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                        aria-label={t('docs.pane.close')}
                        onClick={onClose}
                    >
                        <X className="h-4 w-4" />
                    </Button>
                </div>
                <div className="min-h-0 flex-1 overflow-y-auto p-4 scrollbar-thin">
                    <TabsContent value="outline" className="mt-0">
                        {outline}
                    </TabsContent>
                    <TabsContent value="info" className="mt-0">
                        {info}
                    </TabsContent>
                    <TabsContent value="assets" className="mt-0">
                        {assets}
                    </TabsContent>
                    <TabsContent value="versions" className="mt-0">
                        {versions}
                    </TabsContent>
                </div>
            </Tabs>
        </aside>
    );
}
