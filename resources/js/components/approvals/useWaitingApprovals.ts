import { useEffect, useState } from 'react';
import { apiRequest } from '@/lib/http';

const CHANGED = 'compasify:approvals-changed';
/** The menu is rebuilt on every page, so the number is kept for a while instead of asked each time. */
const MAX_AGE_MS = 60_000;

let known: { organizationId: number; count: number; at: number } | null = null;
let asking: { organizationId: number; answer: Promise<number | null> } | null = null;

/** Call after answering a request, so that the menu counts again. */
export function approvalsChanged() {
    known = null;
    asking = null;
    window.dispatchEvent(new Event(CHANGED));
}

function ask(organizationId: number): Promise<number | null> {
    if (asking?.organizationId === organizationId) return asking.answer;
    const mine = {
        organizationId,
        answer: apiRequest<{ waiting: number }>('/approvals/inbox/count').then((res) => {
            const count = res.ok ? (res.data?.waiting ?? 0) : null;
            if (asking === mine) {
                asking = null;
                if (count !== null) known = { organizationId, count, at: Date.now() };
            }
            return count;
        }),
    };
    asking = mine;
    return mine.answer;
}

/** How many approval requests wait for the person, or 0 until that is known. */
export function useWaitingApprovals(organizationId: number | null): number {
    const [shown, setShown] = useState(known);

    useEffect(() => {
        let gone = false;
        const refresh = () => {
            if (organizationId === null) return;
            if (known?.organizationId === organizationId && Date.now() - known.at < MAX_AGE_MS) {
                return setShown(known);
            }
            void ask(organizationId).then((count) => {
                if (!gone && count !== null) setShown({ organizationId, count, at: Date.now() });
            });
        };
        refresh();
        window.addEventListener(CHANGED, refresh);
        return () => {
            gone = true;
            window.removeEventListener(CHANGED, refresh);
        };
    }, [organizationId]);

    return waitingIn(organizationId, shown);
}

/** A number counted in another organization says nothing about this one. */
export function waitingIn(
    organizationId: number | null,
    counted: { organizationId: number; count: number } | null,
): number {
    return counted?.organizationId === organizationId ? (counted?.count ?? 0) : 0;
}
