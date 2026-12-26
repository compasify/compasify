import {
    ArrowDownToLine,
    ArrowUpToLine,
    BetweenHorizontalStart,
    ChevronDown,
    Copy,
    Eraser,
    FileText,
    Link as LinkIcon,
    type LucideIcon,
    MoveVertical,
    Trash2,
    X,
} from 'lucide-react';
import { type ReactNode, useEffect, useRef } from 'react';
import { createPortal } from 'react-dom';
import { Button } from '@/components/ui/button';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { useTranslation } from '@/i18n';

function BarButton({
    icon: Icon,
    label,
    danger = false,
    disabled,
    onClick,
}: {
    icon: LucideIcon;
    label: string;
    danger?: boolean;
    disabled?: boolean;
    onClick: () => void;
}) {
    return (
        <Button
            type="button"
            variant="ghost"
            size="icon"
            className={`h-8 w-8 ${danger ? 'text-[var(--danger-fg)]' : ''}`}
            aria-label={label}
            title={label}
            disabled={disabled}
            onClick={onClick}
        >
            <Icon className="h-4 w-4" />
        </Button>
    );
}

function BarMenu({
    icon: Icon,
    label,
    title,
    disabled,
    children,
}: {
    icon: LucideIcon;
    label: string;
    title: string;
    disabled: boolean;
    children: ReactNode;
}) {
    return (
        <DropdownMenu>
            {/* The span keeps the hint readable while the button is off. */}
            <span title={title}>
                <DropdownMenuTrigger asChild disabled={disabled}>
                    <Button type="button" variant="ghost" size="sm" className="h-8 gap-0.5 px-1.5" aria-label={label}>
                        <Icon className="h-4 w-4" />
                        <ChevronDown className="h-3 w-3" />
                    </Button>
                </DropdownMenuTrigger>
            </span>
            <DropdownMenuContent align="center" side="top">
                {children}
            </DropdownMenuContent>
        </DropdownMenu>
    );
}

/** What can be done with the rows that are ticked in a data table. */
export function DatabaseRowBar({
    count,
    sorted,
    onCopyLink,
    onOpen,
    onInsert,
    onDuplicate,
    onMove,
    onClear,
    onDelete,
    onClose,
}: {
    count: number;
    /** A sorted view decides where rows go, so placing them by hand is off. */
    sorted: boolean;
    onCopyLink: () => void;
    onOpen: () => void;
    onInsert: (place: 'before' | 'after') => void;
    onDuplicate: () => void;
    onMove: (to: 'top' | 'bottom') => void;
    onClear: () => void;
    onDelete: () => void;
    onClose: () => void;
}) {
    const { t } = useTranslation();
    const close = useRef(onClose);
    close.current = onClose;

    useEffect(() => {
        const onKeyDown = (e: KeyboardEvent) => {
            const typing = e.target instanceof HTMLElement && e.target.closest('input, textarea, [role="dialog"]');
            if (e.key === 'Escape' && !e.defaultPrevented && !typing) close.current();
        };
        document.addEventListener('keydown', onKeyDown);
        return () => document.removeEventListener('keydown', onKeyDown);
    }, []);

    const placing = (label: string) => (sorted ? t('docs.database.sortedNoPlacing') : label);

    return createPortal(
        <div
            role="toolbar"
            aria-label={t('docs.database.rowActions')}
            data-testid="database-row-bar"
            className="fixed bottom-6 left-1/2 z-40 flex -translate-x-1/2 items-center gap-0.5 rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-1 text-[var(--text-primary)] shadow-[var(--shadow-md)]"
        >
            <span aria-live="polite" className="px-2 text-xs font-semibold whitespace-nowrap">
                {t('docs.database.rowsSelected', { count: String(count) })}
            </span>
            {count === 1 && (
                <>
                    <BarButton icon={LinkIcon} label={t('docs.database.copyRowLink')} onClick={onCopyLink} />
                    <BarButton icon={FileText} label={t('docs.database.openRow')} onClick={onOpen} />
                </>
            )}
            <BarMenu
                icon={BetweenHorizontalStart}
                label={t('docs.database.insertRow')}
                title={placing(t('docs.database.insertRow'))}
                disabled={sorted}
            >
                <DropdownMenuItem className="text-xs" onSelect={() => onInsert('before')}>
                    {t('docs.database.insertAbove')}
                </DropdownMenuItem>
                <DropdownMenuItem className="text-xs" onSelect={() => onInsert('after')}>
                    {t('docs.database.insertBelow')}
                </DropdownMenuItem>
            </BarMenu>
            <BarButton icon={Copy} label={t('docs.database.duplicateRows')} onClick={onDuplicate} />
            <BarMenu
                icon={MoveVertical}
                label={t('docs.database.moveRows')}
                title={placing(t('docs.database.moveRows'))}
                disabled={sorted}
            >
                <DropdownMenuItem className="text-xs" onSelect={() => onMove('top')}>
                    <ArrowUpToLine className="h-3.5 w-3.5" />
                    {t('docs.database.moveToTop')}
                </DropdownMenuItem>
                <DropdownMenuItem className="text-xs" onSelect={() => onMove('bottom')}>
                    <ArrowDownToLine className="h-3.5 w-3.5" />
                    {t('docs.database.moveToBottom')}
                </DropdownMenuItem>
            </BarMenu>
            <BarButton icon={Eraser} label={t('docs.database.clearRows')} onClick={onClear} />
            <BarButton icon={Trash2} label={t('docs.database.deleteRows')} danger onClick={onDelete} />
            <BarButton icon={X} label={t('docs.database.clearSelection')} onClick={onClose} />
        </div>,
        document.body,
    );
}
