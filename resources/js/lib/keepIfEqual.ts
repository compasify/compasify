/** Returns `previous` when both hold the same JSON, so setting it as state does not re-render. */
export function keepIfEqual<T>(previous: T, next: T): T {
    return JSON.stringify(previous) === JSON.stringify(next) ? previous : next;
}
