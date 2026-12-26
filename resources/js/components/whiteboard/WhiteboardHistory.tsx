import { Check, CloudAlert, Loader2, Redo2, Undo2 } from 'lucide-react';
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
            <span className="@max-[640px]:sr-only">{t(`whiteboardHub.save.${board.saveState}`)}</span>
        </span>
    );
}

export function WhiteboardUndo({ board }: { board: WhiteboardState }) {
    const { t } = useTranslation();
    return (
        <>
            <FloatingButton
                icon={Undo2}
                label={t('whiteboardHub.undo')}
                disabled={!board.canUndo}
                onClick={board.undo}
            />
            <FloatingButton
                icon={Redo2}
                label={t('whiteboardHub.redo')}
                disabled={!board.canRedo}
                onClick={board.redo}
            />
        </>
    );
}
