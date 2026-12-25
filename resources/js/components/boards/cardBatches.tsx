import { Fragment, type ReactNode, useEffect, useRef, useState } from 'react';
import type { BoardIssueDto } from '@/types/board';

/** Cards a column draws at first and adds each time its end comes near; lanes stack, so theirs is smaller. */
export const COLUMN_CARD_BATCH = 50;
export const LANE_CARD_BATCH = 10;

export function useCardBatches(issues: BoardIssueDto[], batch: number) {
    const [limit, setLimit] = useState(batch);
    return {
        shown: issues.length > limit ? issues.slice(0, limit) : issues,
        hasMore: issues.length > limit,
        limit,
        showMore: () => setLimit((current) => current + batch),
    };
}

/** Reaches up over the last cards so the next batch is drawn before the reader gets to the end. */
export function NextCardBatch({ limit, onReach }: { limit: number; onReach: () => void }) {
    const ref = useRef<HTMLDivElement>(null);
    const onReachRef = useRef(onReach);
    onReachRef.current = onReach;

    // Observing again after each batch reports the position anew, so a tall screen keeps filling.
    useEffect(() => {
        if (!ref.current) return;
        const observer = new IntersectionObserver((entries) => {
            if (entries.some((entry) => entry.isIntersecting)) onReachRef.current();
        });
        observer.observe(ref.current);
        return () => observer.disconnect();
    }, [limit]);

    return (
        <div aria-hidden="true" className="relative h-px w-full shrink-0">
            <div ref={ref} className="pointer-events-none absolute inset-x-0 bottom-0 h-[50rem]" />
        </div>
    );
}

export function BatchedCards({
    issues,
    children,
}: {
    issues: BoardIssueDto[];
    children: (issue: BoardIssueDto) => ReactNode;
}) {
    const cards = useCardBatches(issues, COLUMN_CARD_BATCH);
    return (
        <>
            {cards.shown.map((issue) => (
                <Fragment key={issue.id}>{children(issue)}</Fragment>
            ))}
            {cards.hasMore && <NextCardBatch limit={cards.limit} onReach={cards.showMore} />}
        </>
    );
}
