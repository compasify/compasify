import { buildJsonHeaders } from '@/lib/http';

export interface IssueRequestResult {
    status: number;
    error: string | null;
    body: Record<string, unknown>;
}

export function readApiError(payload: unknown, fallback: string): string {
    if (!payload || typeof payload !== 'object') return fallback;
    const { message, error, errors } = payload as Record<string, unknown>;
    if (errors && typeof errors === 'object') {
        const first = Object.values(errors as Record<string, unknown>)[0];
        const text = Array.isArray(first) ? first[0] : first;
        if (typeof text === 'string' && text.trim()) return text;
    }
    if (typeof message === 'string' && message.trim()) return message;
    if (typeof error === 'string' && error.trim()) return error;
    return fallback;
}

export async function sendIssueRequest(
    url: string,
    method: 'POST' | 'PATCH' | 'DELETE',
    payload: unknown,
    fallback: string,
): Promise<IssueRequestResult> {
    try {
        const res = await fetch(url, {
            method,
            headers: buildJsonHeaders(),
            body: payload === undefined ? undefined : JSON.stringify(payload),
        });
        const body = ((await res.json().catch(() => null)) ?? {}) as Record<string, unknown>;
        return { status: res.status, error: res.ok ? null : readApiError(body, fallback), body };
    } catch {
        return { status: 0, error: fallback, body: {} };
    }
}
