import type { LucideIcon } from 'lucide-react';
import * as React from 'react';
import { Button } from '@/components/ui/button';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { cn } from '@/lib/utils';

export interface ToolbarToggleProps extends Omit<React.ComponentPropsWithoutRef<typeof Button>, 'value'> {
    icon: LucideIcon;
    label: string;
    /** The value this control filters the list by, shown beside the icon while it applies. */
    value?: string;
    active?: boolean;
}

/** Icon button for toolbar panels and menus, named by a tooltip. */
export const ToolbarToggle = React.forwardRef<HTMLButtonElement, ToolbarToggleProps>(
    ({ icon: Icon, label, value, active = false, className, ...props }, ref) => (
        <Tooltip delayDuration={200}>
            <TooltipTrigger asChild>
                <Button
                    ref={ref}
                    type="button"
                    size={value ? 'sm' : 'icon'}
                    variant="outline"
                    aria-label={value ? `${label}: ${value}` : label}
                    className={cn(
                        'shrink-0',
                        (active || value) &&
                            'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]',
                        className,
                    )}
                    {...props}
                >
                    <Icon className="h-4 w-4" />
                    {value && <span className="max-w-32 truncate">{value}</span>}
                </Button>
            </TooltipTrigger>
            <TooltipContent>{label}</TooltipContent>
        </Tooltip>
    ),
);
ToolbarToggle.displayName = 'ToolbarToggle';
