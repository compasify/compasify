import { X } from 'lucide-react';
import type { ReactNode } from 'react';
import { Button } from '@/components/ui/button';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { useTranslation } from '@/i18n';

export type PaneTab = 'outline' | 'info' | 'assets' | 'versions';
export const PANE_TABS: PaneTab[] = ['outline', 'info', 'assets', 'versions'];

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
            className="sticky top-14 flex h-[calc(100vh-3.5rem)] w-80 shrink-0 flex-col self-start border-l border-[var(--border-default)] bg-[var(--bg-elevated)] max-lg:fixed max-lg:right-0 max-lg:z-30 max-lg:shadow-[var(--shadow-lg)]"
        >
            <Tabs value={tab} onValueChange={(v) => onTabChange(v as PaneTab)} className="flex min-h-0 flex-1 flex-col">
                <div className="flex items-center gap-1 border-b border-[var(--border-subtle)] px-2 py-2">
                    <TabsList className="flex-1">
                        <TabsTrigger value="outline" className="flex-1 text-xs" data-testid="pane-tab-outline">
                            {t('docs.pane.outline')}
                        </TabsTrigger>
                        <TabsTrigger value="info" className="flex-1 text-xs" data-testid="pane-tab-info">
                            {t('docs.pane.info')}
                        </TabsTrigger>
                        <TabsTrigger value="assets" className="flex-1 text-xs" data-testid="pane-tab-assets">
                            {t('docs.pane.assets')}
                        </TabsTrigger>
                        <TabsTrigger value="versions" className="flex-1 text-xs" data-testid="pane-tab-versions">
                            {t('docs.pane.versions')}
                        </TabsTrigger>
                    </TabsList>
                    <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        className="h-7 w-7 shrink-0"
                        aria-label={t('docs.pane.close')}
                        onClick={onClose}
                    >
                        <X className="h-4 w-4" />
                    </Button>
                </div>
                <div className="min-h-0 flex-1 overflow-y-auto p-3">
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
