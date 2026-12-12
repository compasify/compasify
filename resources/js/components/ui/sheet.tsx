import * as DialogPrimitive from '@radix-ui/react-dialog';
import { cva, type VariantProps } from 'class-variance-authority';
import { X } from 'lucide-react';
import * as React from 'react';
import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';

export const Sheet = DialogPrimitive.Root;
export const SheetTrigger = DialogPrimitive.Trigger;
export const SheetClose = DialogPrimitive.Close;
export const SheetPortal = DialogPrimitive.Portal;

export const SheetOverlay = React.forwardRef<
    React.ComponentRef<typeof DialogPrimitive.Overlay>,
    React.ComponentPropsWithoutRef<typeof DialogPrimitive.Overlay>
>(({ className, ...props }, ref) => (
    <DialogPrimitive.Overlay
        ref={ref}
        className={cn('fixed inset-0 z-50 bg-[var(--bg-overlay)] backdrop-blur-[2px] transition-opacity', className)}
        {...props}
    />
));
SheetOverlay.displayName = DialogPrimitive.Overlay.displayName;

const sheetVariants = cva(
    'fixed z-50 flex flex-col gap-4 bg-[var(--bg-elevated)] text-[var(--text-primary)] shadow-[var(--shadow-lg)] transition-transform duration-200 ease-out focus:outline-none',
    {
        variants: {
            side: {
                top: 'inset-x-0 top-0 border-b border-[var(--border-default)] p-6',
                bottom: 'inset-x-0 bottom-0 border-t border-[var(--border-default)] p-6',
                left: 'inset-y-0 left-0 h-full w-80 max-w-[90vw] border-r border-[var(--border-default)] p-5',
                right: 'inset-y-0 right-0 h-full w-96 max-w-[92vw] border-l border-[var(--border-default)] p-6',
            },
        },
        defaultVariants: {
            side: 'right',
        },
    },
);

export interface SheetContentProps
    extends React.ComponentPropsWithoutRef<typeof DialogPrimitive.Content>, VariantProps<typeof sheetVariants> {}

export const SheetContent = React.forwardRef<React.ComponentRef<typeof DialogPrimitive.Content>, SheetContentProps>(
    ({ side = 'right', className, children, ...props }, ref) => {
        const { t } = useTranslation();
        return (
            <SheetPortal>
                <SheetOverlay />
                <DialogPrimitive.Content ref={ref} className={cn(sheetVariants({ side }), className)} {...props}>
                    {children}
                    <DialogPrimitive.Close
                        aria-label={t('common.close')}
                        className="absolute top-4 right-4 rounded-md p-1.5 text-[var(--text-muted)] transition-colors hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] cursor-pointer"
                    >
                        <X className="h-4 w-4" />
                    </DialogPrimitive.Close>
                </DialogPrimitive.Content>
            </SheetPortal>
        );
    },
);
SheetContent.displayName = DialogPrimitive.Content.displayName;

export function SheetHeader({ className, ...props }: React.HTMLAttributes<HTMLDivElement>) {
    return <div className={cn('flex flex-col gap-1.5 pr-6 text-left', className)} {...props} />;
}

export function SheetFooter({ className, ...props }: React.HTMLAttributes<HTMLDivElement>) {
    return (
        <div className={cn('mt-auto flex flex-col-reverse gap-2 sm:flex-row sm:justify-end', className)} {...props} />
    );
}

export const SheetTitle = React.forwardRef<
    React.ComponentRef<typeof DialogPrimitive.Title>,
    React.ComponentPropsWithoutRef<typeof DialogPrimitive.Title>
>(({ className, ...props }, ref) => (
    <DialogPrimitive.Title
        ref={ref}
        className={cn('text-base font-semibold text-[var(--text-primary)]', className)}
        {...props}
    />
));
SheetTitle.displayName = DialogPrimitive.Title.displayName;

export const SheetDescription = React.forwardRef<
    React.ComponentRef<typeof DialogPrimitive.Description>,
    React.ComponentPropsWithoutRef<typeof DialogPrimitive.Description>
>(({ className, ...props }, ref) => (
    <DialogPrimitive.Description ref={ref} className={cn('text-sm text-[var(--text-muted)]', className)} {...props} />
));
SheetDescription.displayName = DialogPrimitive.Description.displayName;
