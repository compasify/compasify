import { Check, CloudAlert, Loader2, Redo2, Undo2 } from 'lucide-react';
import { ToolbarToggle } from '@/components/boards/ToolbarToggle';
import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';
import type { WhiteboardState } from '@/lib/whiteboard/useWhiteboard';
import { FloatingButton } from './WhiteboardPalette';

export function WhiteboardSaveState({ board }: { board: WhiteboardState }) {
    const { t } = useTranslation();
    const Icon = { saving: Loader2, error: CloudAlert, saved: Check }[board.saveState];
    return (
        <span
            role="status"
            title={board.error ?? undefined}
            className={cn(
                'flex items-center gap-1.5 text-xs',
                board.saveState === 'error' ? 'text-[var(--danger-fg)]' : 'text-[var(--text-muted)]',
            )}
            data-testid="whiteboard-save-state"
        >
            <Icon className={cn('h-3.5 w-3.5', board.saveState === 'saving' && 'animate-spin')} />
            {t(`whiteboardHub.save.${board.saveState}`)}
        </span>
    );
}

/** `floating` is for a bar that lies on the board instead of a toolbar above it. */
export function WhiteboardUndo({ board, floating }: { board: WhiteboardState; floating?: boolean }) {
    const { t } = useTranslation();
    const Control = floating ? FloatingButton : ToolbarToggle;
    return (
        <>
            <Control icon={Undo2} label={t('whiteboardHub.undo')} disabled={!board.canUndo} onClick={board.undo} />
            <Control icon={Redo2} label={t('whiteboardHub.redo')} disabled={!board.canRedo} onClick={board.redo} />
        </>
    );
}
