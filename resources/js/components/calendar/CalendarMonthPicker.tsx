import { ChevronDown, ChevronLeft, ChevronRight } from 'lucide-react';
import { useState } from 'react';
import { Button } from '@/components/ui/button';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { useTranslation } from '@/i18n';
import { formatIsoDateUtc, parseIsoDateUtc } from '@/lib/views/calendarUtils';

export function CalendarMonthPicker({
    label,
    anchorDate,
    onSelect,
}: {
    label: string;
    anchorDate: string;
    onSelect: (date: string) => void;
}) {
    const { t, locale } = useTranslation();
    const anchor = parseIsoDateUtc(anchorDate);
    const [open, setOpen] = useState(false);
    const [year, setYear] = useState(anchor.getUTCFullYear());
    const monthName = new Intl.DateTimeFormat(locale === 'vi' ? 'vi-VN' : 'en-US', { month: 'short', timeZone: 'UTC' });

    return (
        <Popover
            open={open}
            onOpenChange={(next) => {
                if (next) setYear(anchor.getUTCFullYear());
                setOpen(next);
            }}
        >
            <h2 className="text-xs font-medium" data-testid="calendar-heading">
                <PopoverTrigger asChild>
                    <button
                        type="button"
                        data-testid="calendar-month-picker-btn"
                        className="inline-flex h-7 cursor-pointer items-center gap-1 rounded px-1 whitespace-nowrap hover:bg-[var(--bg-hover)] focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:outline-none"
                    >
                        {label}
                        <ChevronDown className="size-3 text-[var(--text-muted)]" />
                    </button>
                </PopoverTrigger>
            </h2>
            <PopoverContent align="center" className="w-60 p-2" aria-label={t('views.calendar.pickMonth')}>
                <div className="flex items-center justify-between pb-1.5">
                    <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        className="size-7"
                        aria-label={String(year - 1)}
                        onClick={() => setYear(year - 1)}
                    >
                        <ChevronLeft className="size-4" />
                    </Button>
                    <span className="text-xs font-semibold">{year}</span>
                    <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        className="size-7"
                        aria-label={String(year + 1)}
                        onClick={() => setYear(year + 1)}
                    >
                        <ChevronRight className="size-4" />
                    </Button>
                </div>
                <div className="grid grid-cols-3 gap-1">
                    {Array.from({ length: 12 }, (_, month) => {
                        const first = new Date(Date.UTC(year, month, 1));
                        const current = year === anchor.getUTCFullYear() && month === anchor.getUTCMonth();
                        return (
                            <button
                                key={month}
                                type="button"
                                aria-pressed={current}
                                data-testid={`calendar-month-${month + 1}`}
                                onClick={() => {
                                    setOpen(false);
                                    onSelect(formatIsoDateUtc(first));
                                }}
                                className={`cursor-pointer rounded-md px-2 py-1.5 text-xs focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:outline-none ${
                                    current
                                        ? 'bg-[var(--accent-subtle)] font-medium text-[var(--accent-fg)]'
                                        : 'hover:bg-[var(--bg-hover)]'
                                }`}
                            >
                                {monthName.format(first)}
                            </button>
                        );
                    })}
                </div>
            </PopoverContent>
        </Popover>
    );
}
