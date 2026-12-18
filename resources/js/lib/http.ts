import { echo, echoIsConfigured } from '@laravel/echo-react';

export function getXsrfToken(): string {
    if (typeof document === 'undefined') return '';
    const match = document.cookie.match(/(?:^|;\s*)XSRF-TOKEN=([^;]+)/);
    return match ? decodeURIComponent(match[1]) : '';
}

export function getSocketId(): string | undefined {
    try {
        return echoIsConfigured() ? echo().socketId() : undefined;
    } catch {
        return undefined;
    }
}

export function buildJsonHeaders(): Record<string, string> {
    const headers: Record<string, string> = {
        Accept: 'application/json',
        'Content-Type': 'application/json',
    };
    const xsrf = getXsrfToken();
    if (xsrf) {
        headers['X-XSRF-TOKEN'] = xsrf;
    }
    const sid = getSocketId();
    if (sid) {
        headers['X-Socket-ID'] = sid;
    }
    return headers;
}

export function buildUploadHeaders(): Record<string, string> {
    const headers: Record<string, string> = {
        Accept: 'application/json',
    };
    const xsrf = getXsrfToken();
    if (xsrf) {
        headers['X-XSRF-TOKEN'] = xsrf;
    }
    const sid = getSocketId();
    if (sid) {
        headers['X-Socket-ID'] = sid;
    }
    return headers;
}

export interface ApiResult<T = Record<string, unknown>> {
    ok: boolean;
    status: number;
    data: T | null;
    error: string | null;
}

export function extractApiError(body: unknown, fallback: string): string {
    if (typeof body === 'string') {
        const trimmed = body.trim();
        return trimmed.length > 0 ? trimmed : fallback;
    }
    if (body && typeof body === 'object') {
        const record = body as Record<string, unknown>;
        if (record.errors && typeof record.errors === 'object' && !Array.isArray(record.errors)) {
            for (const val of Object.values(record.errors as Record<string, unknown>)) {
                if (Array.isArray(val)) {
                    const first = val.find((item) => typeof item === 'string' && item.trim().length > 0);
                    if (typeof first === 'string') {
                        return first.trim();
                    }
                } else if (typeof val === 'string' && val.trim().length > 0) {
                    return val.trim();
                }
            }
        }
        if (typeof record.message === 'string' && record.message.trim().length > 0) {
            return record.message.trim();
        }
        if (typeof record.error === 'string' && record.error.trim().length > 0) {
            return record.error.trim();
        }
    }
    return fallback;
}

export async function apiRequest<T = Record<string, unknown>>(
    url: string,
    options?: { method?: 'GET' | 'POST' | 'PATCH' | 'PUT' | 'DELETE'; body?: unknown; fallbackError?: string },
): Promise<ApiResult<T>> {
    const method = options?.method ?? 'GET';
    const fallback = options?.fallbackError ?? 'Request failed.';
    try {
        const res = await fetch(url, {
            method,
            headers: buildJsonHeaders(),
            credentials: 'same-origin',
            body: options?.body !== undefined && method !== 'GET' ? JSON.stringify(options.body) : undefined,
        });

        const rawText = await res.text();
        let parsed: unknown = null;
        if (rawText.trim().length > 0) {
            try {
                parsed = JSON.parse(rawText);
            } catch {
                parsed = rawText;
            }
        }

        if (res.ok) {
            return {
                ok: true,
                status: res.status,
                data: (parsed && typeof parsed === 'object' ? parsed : null) as T | null,
                error: null,
            };
        }

        return {
            ok: false,
            status: res.status,
            data: (parsed && typeof parsed === 'object' ? parsed : null) as T | null,
            error: extractApiError(parsed, fallback),
        };
    } catch (err) {
        return {
            ok: false,
            status: 0,
            data: null,
            error: err instanceof Error && err.message.trim().length > 0 ? err.message : fallback,
        };
    }
}
