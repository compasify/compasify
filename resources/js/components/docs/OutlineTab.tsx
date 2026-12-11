import { useEffect, useState } from 'react';
import { scrollToHeading } from '@/components/editor/extensions/TocBlockNode';
import { useTranslation } from '@/i18n';
import type { DocHeading } from '@/types/docs';

export function OutlineTab({ headings }: { headings: DocHeading[] }) {
    const { t } = useTranslation();
    const [activeId, setActiveId] = useState<string | null>(headings[0]?.id ?? null);

    useEffect(() => {
        if (typeof IntersectionObserver === 'undefined' || headings.length === 0) return;
        const visible = new Map<string, number>();
        const observer = new IntersectionObserver(
            (entries) => {
                for (const entry of entries) {
                    const id = entry.target.id;
                    if (entry.isIntersecting) visible.set(id, entry.boundingClientRect.top);
                    else visible.delete(id);
                }
                if (visible.size > 0) {
                    const first = headings.find((h) => visible.has(h.id));
                    if (first) setActiveId(first.id);
                }
            },
            { rootMargin: '-110px 0px -60% 0px', threshold: [0, 1] },
        );
        const frame = requestAnimationFrame(() => {
            for (const h of headings) {
                const el = document.getElementById(h.id);
                if (el) observer.observe(el);
            }
        });
        return () => {
            cancelAnimationFrame(frame);
            observer.disconnect();
        };
    }, [headings]);

    if (headings.length === 0) {
        return <p className="px-1 py-6 text-center text-xs text-[var(--text-muted)]">{t('docs.outline.empty')}</p>;
    }

    const minLevel = Math.min(...headings.map((h) => h.level));

    return (
        <nav aria-label={t('docs.pane.outline')} data-testid="doc-outline">
            <ul className="space-y-0.5 border-l border-[var(--border-subtle)]">
                {headings.map((h) => {
                    const active = h.id === activeId;
                    return (
                        <li key={h.id}>
                            <button
                                type="button"
                                onClick={() => {
                                    setActiveId(h.id);
                                    scrollToHeading(h.id);
                                }}
                                data-testid={`outline-item-${h.id}`}
                                data-active={active ? 'true' : 'false'}
                                className={`-ml-px block w-full cursor-pointer truncate border-l-2 py-1 pr-2 text-left text-[13px] transition-colors ${
                                    active
                                        ? 'border-[var(--accent-primary)] font-medium text-[var(--accent-fg)]'
                                        : 'border-transparent text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                                }`}
                                style={{ paddingLeft: `${(h.level - minLevel) * 12 + 10}px` }}
                            >
                                {h.text}
                            </button>
                        </li>
                    );
                })}
            </ul>
        </nav>
    );
}
