import { ChevronRight } from 'lucide-react';
import { type ComponentType, type MouseEvent, useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { cn } from '@/lib/utils';

export interface AdminSubMenuItem {
    id: string;
    label: string;
    href: string;
    icon?: ComponentType<{ className?: string }>;
    active: boolean;
    onSelect?: () => void;
}

export function AdminSidebarMenu({
    id,
    label,
    icon: Icon,
    items,
    onNavigate,
}: {
    id: string;
    label: string;
    icon: ComponentType<{ className?: string }>;
    items: AdminSubMenuItem[];
    onNavigate: (event: MouseEvent<HTMLAnchorElement>, href: string, onSelect?: () => void) => void;
}) {
    const hasActiveChild = items.some((item) => item.active);
    const [expanded, setExpanded] = useState(hasActiveChild);
    const [flyoutPos, setFlyoutPos] = useState<{ top: number; left: number } | null>(null);
    const triggerRef = useRef<HTMLButtonElement | null>(null);
    const closeTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

    useEffect(() => {
        if (hasActiveChild) {
            setExpanded(true);
        }
    }, [hasActiveChild]);

    useEffect(() => {
        return () => {
            if (closeTimerRef.current) clearTimeout(closeTimerRef.current);
        };
    }, []);

    function cancelClose() {
        if (closeTimerRef.current) {
            clearTimeout(closeTimerRef.current);
            closeTimerRef.current = null;
        }
    }

    function scheduleClose() {
        cancelClose();
        closeTimerRef.current = setTimeout(() => {
            setFlyoutPos(null);
        }, 120);
    }

    function openFlyout() {
        if (expanded || !triggerRef.current) return;
        cancelClose();
        const rect = triggerRef.current.getBoundingClientRect();
        const estimatedHeight = Math.min(items.length * 34 + 44, window.innerHeight - 80);
        const maxTop = Math.max(64, window.innerHeight - estimatedHeight - 12);
        const top = Math.max(64, Math.min(rect.top - 4, maxTop));
        setFlyoutPos({ top, left: rect.right + 6 });
    }

    function toggleExpanded() {
        cancelClose();
        setFlyoutPos(null);
        setExpanded((prev) => !prev);
    }

    return (
        <div className="relative" data-testid={`sidebar-submenu-${id}`}>
            <button
                ref={triggerRef}
                type="button"
                aria-expanded={expanded}
                data-testid={`sidebar-submenu-trigger-${id}`}
                onClick={toggleExpanded}
                onMouseEnter={openFlyout}
                onMouseLeave={scheduleClose}
                className={cn(
                    'group flex w-full cursor-pointer items-center gap-2.5 rounded-md px-2.5 py-2 text-left text-[13px] transition-colors',
                    hasActiveChild
                        ? 'bg-[var(--accent-subtle)]/70 font-medium text-[var(--accent-fg)]'
                        : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]',
                )}
            >
                <Icon
                    className={cn(
                        'size-4 shrink-0',
                        hasActiveChild
                            ? 'text-[var(--accent-fg)]'
                            : 'text-[var(--text-muted)] group-hover:text-[var(--text-primary)]',
                    )}
                />
                <span className="flex-1 truncate">{label}</span>
                <ChevronRight
                    className={cn(
                        'size-3.5 shrink-0 text-[var(--text-muted)] transition-transform duration-150',
                        expanded && 'rotate-90',
                    )}
                />
            </button>

            {expanded && (
                <div
                    className="mt-1 ml-3.5 space-y-0.5 border-l border-[var(--border-subtle)] pl-2.5"
                    data-testid={`sidebar-submenu-panel-${id}`}
                >
                    {items.map((item) => {
                        const ItemIcon = item.icon;
                        return (
                            <a
                                key={item.id}
                                href={item.href}
                                onClick={(e) => onNavigate(e, item.href, item.onSelect)}
                                aria-current={item.active ? 'page' : undefined}
                                data-testid={`sidebar-subitem-${item.id}`}
                                className={cn(
                                    'flex items-center gap-2 rounded-md px-2.5 py-1.5 text-[12.5px] transition-colors',
                                    item.active
                                        ? 'bg-[var(--accent-subtle)] font-medium text-[var(--accent-fg)]'
                                        : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]',
                                )}
                            >
                                {ItemIcon && (
                                    <ItemIcon
                                        className={cn(
                                            'size-3.5 shrink-0',
                                            item.active ? 'text-[var(--accent-fg)]' : 'text-[var(--text-muted)]',
                                        )}
                                    />
                                )}
                                <span className="truncate">{item.label}</span>
                            </a>
                        );
                    })}
                </div>
            )}

            {/* GitLab-style hover right flyout when collapsed (portaled to body to escape sidebar stacking context) */}
            {!expanded &&
                flyoutPos &&
                typeof document !== 'undefined' &&
                createPortal(
                    <div
                        role="menu"
                        aria-label={label}
                        data-testid={`sidebar-submenu-flyout-${id}`}
                        onMouseEnter={cancelClose}
                        onMouseLeave={scheduleClose}
                        style={{ top: flyoutPos.top, left: flyoutPos.left }}
                        className="fixed z-[60] max-h-[calc(100dvh-5rem)] w-56 overflow-y-auto rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-1.5 shadow-lg"
                    >
                        <p className="px-2.5 pt-1 pb-1.5 text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                            {label}
                        </p>
                        <div className="space-y-0.5">
                            {items.map((item) => {
                                const ItemIcon = item.icon;
                                return (
                                    <a
                                        key={item.id}
                                        href={item.href}
                                        role="menuitem"
                                        onClick={(e) => {
                                            setFlyoutPos(null);
                                            onNavigate(e, item.href, item.onSelect);
                                        }}
                                        aria-current={item.active ? 'page' : undefined}
                                        className={cn(
                                            'flex items-center gap-2 rounded-md px-2.5 py-1.5 text-[13px] transition-colors',
                                            item.active
                                                ? 'bg-[var(--accent-subtle)] font-medium text-[var(--accent-fg)]'
                                                : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]',
                                        )}
                                    >
                                        {ItemIcon && (
                                            <ItemIcon
                                                className={cn(
                                                    'size-3.5 shrink-0',
                                                    item.active
                                                        ? 'text-[var(--accent-fg)]'
                                                        : 'text-[var(--text-muted)]',
                                                )}
                                            />
                                        )}
                                        <span className="truncate">{item.label}</span>
                                    </a>
                                );
                            })}
                        </div>
                    </div>,
                    document.body,
                )}
        </div>
    );
}
