import { ChevronLeft, ChevronRight } from 'lucide-react';
import { type ReactNode, type RefObject, useCallback, useEffect, useState } from 'react';
import { useTranslation } from '@/i18n';

const FADE = '2rem';

/**
 * Horizontal tab list without a scrollbar: overflowing edges fade out, and
 * floating arrows appear on hover. Touch and trackpad scrolling keep working.
 */
export function TabScroller({
    label,
    scrollRef,
    children,
}: {
    label: string;
    scrollRef: RefObject<HTMLDivElement | null>;
    children: ReactNode;
}) {
    const { t } = useTranslation();
    const [canScrollLeft, setCanScrollLeft] = useState(false);
    const [canScrollRight, setCanScrollRight] = useState(false);

    const measure = useCallback(() => {
        const list = scrollRef.current;
        if (!list) return;
        setCanScrollLeft(list.scrollLeft > 1);
        setCanScrollRight(list.scrollLeft + list.clientWidth < list.scrollWidth - 1);
    }, [scrollRef]);

    // Tabs can be added, renamed or hidden without resizing the list itself.
    useEffect(measure);

    useEffect(() => {
        const list = scrollRef.current;
        if (!list) return;
        const observer = new ResizeObserver(measure);
        observer.observe(list);
        return () => observer.disconnect();
    }, [measure, scrollRef]);

    const scroll = (direction: -1 | 1) => {
        const list = scrollRef.current;
        list?.scrollBy({ left: direction * list.clientWidth * 0.7, behavior: 'smooth' });
    };

    const mask =
        canScrollLeft || canScrollRight
            ? `linear-gradient(to right, transparent, black ${canScrollLeft ? FADE : '0px'}, black calc(100% - ${canScrollRight ? FADE : '0px'}), transparent)`
            : undefined;

    return (
        <div className="group/tabs relative min-w-0">
            <div
                ref={scrollRef}
                role="tablist"
                aria-label={label}
                onScroll={measure}
                style={{ maskImage: mask }}
                className="flex scroll-px-8 items-center gap-0.5 overflow-x-auto overflow-y-hidden [scrollbar-width:none] [&::-webkit-scrollbar]:hidden"
            >
                {children}
            </div>
            {[
                { show: canScrollLeft, direction: -1 as const, Icon: ChevronLeft, side: 'left-0' },
                { show: canScrollRight, direction: 1 as const, Icon: ChevronRight, side: 'right-0' },
            ].map(
                ({ show, direction, Icon, side }) =>
                    show && (
                        // Keyboard users reach every tab with Tab, which scrolls it into view.
                        <button
                            key={side}
                            type="button"
                            tabIndex={-1}
                            aria-label={t(direction < 0 ? 'projects.tabs.scrollLeft' : 'projects.tabs.scrollRight')}
                            data-testid={direction < 0 ? 'project-tabs-scroll-left' : 'project-tabs-scroll-right'}
                            onClick={() => scroll(direction)}
                            className={`absolute top-0 ${side} grid size-7 cursor-pointer place-items-center rounded-full border border-[var(--border-default)] bg-[var(--bg-elevated)] text-[var(--text-secondary)] opacity-0 shadow-md transition-opacity group-hover/tabs:opacity-100 hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] pointer-coarse:hidden`}
                        >
                            <Icon className="size-4" />
                        </button>
                    ),
            )}
        </div>
    );
}
