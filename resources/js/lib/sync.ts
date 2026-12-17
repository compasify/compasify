import { buildJsonHeaders } from '@/lib/http';

export async function request<T>(
    path: string,
    body?: unknown,
    method?: 'GET' | 'POST' | 'PATCH' | 'DELETE',
): Promise<T> {
    const resolvedMethod = method ?? (body !== undefined ? 'POST' : 'GET');
    const response = await fetch('/admin/sync/' + path, {
        method: resolvedMethod,
        headers: buildJsonHeaders(),
        mode: 'same-origin',
        credentials: 'same-origin',
        redirect: 'error',
        cache: 'no-store',
        body: body !== undefined ? JSON.stringify(body) : undefined,
    });
    if (
        path !== 'sources' &&
        [401, 403, 404].includes(response.status) &&
        typeof window !== 'undefined' &&
        /^(jira|redmine|catalog)(\/|$)/.test(path)
    ) {
        window.dispatchEvent(new Event('sync:access-lost'));
    }
    if (!response.ok || !response.headers.get('content-type')?.includes('application/json')) throw response.status;
    return response.json();
}
