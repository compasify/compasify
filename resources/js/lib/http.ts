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
