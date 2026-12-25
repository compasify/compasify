import { CalendarDays, CalendarOff, Plus } from 'lucide-react';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuLabel,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { useTranslation } from '@/i18n';
import type { CalendarViewMode } from '@/types/views';

const ICON = 'h-4 w-4 shrink-0 text-[var(--text-muted)]';

export interface CalendarDayMenuTarget {
    date: string;
    x: number;
    y: number;
}

/** What a right-click on an empty part of a day offers. */
export function CalendarDayMenu({
    target,
    dateLabel,
    viewMode,
    dayOff,
    onCreate,
    onSwitchView,
    onToggleDayOff,
    onClose,
}: {
    target: CalendarDayMenuTarget;
    dateLabel: string;
    viewMode: CalendarViewMode;
    dayOff: boolean;
    /** Left out for people who cannot create issues here. */
    onCreate?: () => void;
    onSwitchView: (view: CalendarViewMode) => void;
    onToggleDayOff: () => void;
    onClose: () => void;
}) {
    const { t } = useTranslation();
    const otherView = viewMode === 'month' ? 'week' : 'month';
    return (
        <DropdownMenu open onOpenChange={(open) => !open && onClose()}>
            <DropdownMenuTrigger asChild>
                <button
                    type="button"
                    aria-hidden="true"
                    tabIndex={-1}
                    className="pointer-events-none fixed size-px opacity-0"
                    style={{ left: target.x, top: target.y }}
                />
            </DropdownMenuTrigger>
            <DropdownMenuContent
                side="right"
                align="start"
                sideOffset={2}
                collisionPadding={8}
                className="w-56"
                data-testid="calendar-day-menu"
                onContextMenu={(event) => event.preventDefault()}
                onCloseAutoFocus={(event) => event.preventDefault()}
            >
                <DropdownMenuLabel>{dateLabel}</DropdownMenuLabel>
                {onCreate && (
                    <DropdownMenuItem onSelect={onCreate} data-testid="calendar-day-menu-create">
                        <Plus className={ICON} />
                        {t('views.calendar.quickCreate')}
                    </DropdownMenuItem>
                )}
                <DropdownMenuItem onSelect={() => onSwitchView(otherView)} data-testid="calendar-day-menu-view">
                    <CalendarDays className={ICON} />
                    {t(otherView === 'week' ? 'views.calendar.openWeek' : 'views.calendar.openMonth')}
                </DropdownMenuItem>
                <DropdownMenuSeparator />
                <DropdownMenuItem onSelect={onToggleDayOff} data-testid="calendar-day-menu-day-off">
                    <CalendarOff className={ICON} />
                    {t(dayOff ? 'views.calendar.unmarkDayOff' : 'views.calendar.markDayOff')}
                </DropdownMenuItem>
            </DropdownMenuContent>
        </DropdownMenu>
    );
}
