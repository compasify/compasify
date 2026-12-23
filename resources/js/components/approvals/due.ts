/** The chosen day counts in full, so nothing is late before it ends. */
export function dueAtFromDay(day: string): string | null {
    return day ? new Date(`${day}T23:59:59`).toISOString() : null;
}

/** Today, the earliest day a date input offers. */
export function today(): string {
    return dayFromDueAt(new Date().toISOString());
}

/** The due date to send again with a request: none when it has passed. */
export function stillAhead(dueAt: string | null): string | null {
    return dueAt && new Date(dueAt) > new Date() ? dueAt : null;
}

/** The day a due date falls on here, as a date input takes it. */
export function dayFromDueAt(dueAt: string | null): string {
    return dueAt ? new Date(dueAt).toLocaleDateString('sv-SE') : '';
}
