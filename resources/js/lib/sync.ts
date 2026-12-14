import { buildJsonHeaders } from '@/lib/http';

export async function request<T>(path: string, body?: unknown): Promise<T> {
    const response = await fetch('/admin/sync/' + path, {
        method: body ? 'POST' : 'GET',
        headers: buildJsonHeaders(),
        mode: 'same-origin',
        credentials: 'same-origin',
        redirect: 'error',
        cache: 'no-store',
        body: body ? JSON.stringify(body) : undefined,
    });
    if (!response.ok || !response.headers.get('content-type')?.includes('application/json')) throw response.status;
    return response.json();
}
