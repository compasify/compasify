import { Info, ListTree, MessageSquare, Sparkles } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { useTranslation } from '@/i18n';
import type { PaneTab } from './RightNavigationPane';

export function PageFloatingControls({
    paneOpen,
    paneTab,
    commentCount,
    aiEnabled = false,
    onSelectPaneTab,
    onOpenComments,
    onOpenAiAssistant,
}: {
    paneOpen: boolean;
    paneTab: PaneTab;
    commentCount: number;
    aiEnabled?: boolean;
    onSelectPaneTab: (tab: 'outline' | 'info') => void;
    onOpenComments: () => void;
    onOpenAiAssistant?: () => void;
}) {
    const { t } = useTranslation();

    return (
        <div
            role="toolbar"
            aria-label={t('docs.floatingRail.ariaLabel')}
            data-testid="page-floating-controls"
            data-print-hidden
            className="pointer-events-auto absolute right-4 bottom-5 z-20 hidden flex-col gap-1 rounded-xl border border-[var(--border-default)] bg-[var(--bg-elevated)]/95 p-1.5 shadow-[var(--shadow-md)] backdrop-blur-xs sm:flex"
        >
            <Tooltip>
                <TooltipTrigger asChild>
                    <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        aria-label={t('docs.floatingRail.toc')}
                        aria-pressed={paneOpen && paneTab === 'outline'}
                        data-testid="floating-toc"
                        onClick={() => onSelectPaneTab('outline')}
                        className={`h-8 w-8 rounded-lg ${
                            paneOpen && paneTab === 'outline'
                                ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                : 'text-[var(--text-secondary)]'
                        }`}
                    >
                        <ListTree className="h-4 w-4" />
                    </Button>
                </TooltipTrigger>
                <TooltipContent side="left">{t('docs.floatingRail.toc')}</TooltipContent>
            </Tooltip>

            <Tooltip>
                <TooltipTrigger asChild>
                    <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        aria-label={t('docs.floatingRail.details')}
                        aria-pressed={paneOpen && paneTab === 'info'}
                        data-testid="floating-details"
                        onClick={() => onSelectPaneTab('info')}
                        className={`h-8 w-8 rounded-lg ${
                            paneOpen && paneTab === 'info'
                                ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                : 'text-[var(--text-secondary)]'
                        }`}
                    >
                        <Info className="h-4 w-4" />
                    </Button>
                </TooltipTrigger>
                <TooltipContent side="left">{t('docs.floatingRail.details')}</TooltipContent>
            </Tooltip>

            <Tooltip>
                <TooltipTrigger asChild>
                    <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        aria-label={t('docs.floatingRail.comments')}
                        data-testid="floating-comments"
                        onClick={onOpenComments}
                        className="relative h-8 w-8 rounded-lg text-[var(--text-secondary)]"
                    >
                        <MessageSquare className="h-4 w-4" />
                        {commentCount > 0 && (
                            <span className="absolute -top-0.5 -right-0.5 flex h-3.5 min-w-3.5 items-center justify-center rounded-full bg-[var(--accent-primary)] px-1 text-[9px] font-bold text-white tabular-nums">
                                {commentCount}
                            </span>
                        )}
                    </Button>
                </TooltipTrigger>
                <TooltipContent side="left">{t('docs.floatingRail.comments')}</TooltipContent>
            </Tooltip>

            {aiEnabled && onOpenAiAssistant && (
                <Tooltip>
                    <TooltipTrigger asChild>
                        <Button
                            type="button"
                            variant="ghost"
                            size="icon"
                            aria-label={t('docs.floatingRail.aiAssistant')}
                            data-testid="floating-ai"
                            onClick={onOpenAiAssistant}
                            className="h-8 w-8 rounded-lg text-[var(--accent-fg)]"
                        >
                            <Sparkles className="h-4 w-4" />
                        </Button>
                    </TooltipTrigger>
                    <TooltipContent side="left">{t('docs.floatingRail.aiAssistant')}</TooltipContent>
                </Tooltip>
            )}
        </div>
    );
}
