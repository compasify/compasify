import type { PageApprovalStatus, PageVerificationStatus } from '@/types/docs';

export interface PagePreviewSpace {
    id: number;
    key: string;
    name: string;
    icon_emoji: string | null;
}

export interface PagePreviewOwner {
    id: number;
    name: string;
    avatar_url: string | null;
}

export interface PagePreviewDto {
    id: number;
    title: string;
    icon_emoji: string | null;
    url: string;
    space: PagePreviewSpace | null;
    owner: PagePreviewOwner | null;
    verification_status: PageVerificationStatus;
    verified_until: string | null;
    approval_status: PageApprovalStatus;
    excerpt: string;
    updated_at: string;
}

export type PageLinkPreviewResult =
    | { status: 'ok'; data: PagePreviewDto }
    | { status: 'restricted' }
    | { status: 'error' };

const MAX_CACHE_ENTRIES = 200;
const OK_TTL_MS = 60_000;
const RESTRICTED_TTL_MS = 15_000;
const DOC_PATH_RE = /^(?:\/projects\/\d+)?\/docs\/(\d+)\/?$/;

type CacheEntry = {
    result: PageLinkPreviewResult;
    expiresAt: number;
};

const previewCache = new Map<number, CacheEntry>();
const inFlightRequests = new Map<number, Promise<PageLinkPreviewResult>>();

export function parseInternalDocPageId(href: string | null | undefined): number | null {
    if (!href) return null;
    const trimmed = href.trim();
    if (!trimmed) return null;

    let pathname = trimmed;
    if (trimmed.startsWith('http://') || trimmed.startsWith('https://')) {
        if (typeof window === 'undefined') return null;
        try {
            const parsed = new URL(trimmed, window.location.origin);
            if (parsed.origin !== window.location.origin) return null;
            pathname = parsed.pathname;
        } catch {
            return null;
        }
    } else if (trimmed.startsWith('//') || !trimmed.startsWith('/')) {
        return null;
    } else {
        const qIdx = pathname.indexOf('?');
        if (qIdx >= 0) pathname = pathname.slice(0, qIdx);
        const hIdx = pathname.indexOf('#');
        if (hIdx >= 0) pathname = pathname.slice(0, hIdx);
    }

    const match = DOC_PATH_RE.exec(pathname);
    if (!match) return null;
    const id = Number(match[1]);
    return Number.isInteger(id) && id > 0 ? id : null;
}

export function getCachedPagePreview(pageId: number): PageLinkPreviewResult | null {
    if (!Number.isInteger(pageId) || pageId <= 0) return null;
    const entry = previewCache.get(pageId);
    if (!entry) return null;
    if (Date.now() > entry.expiresAt) {
        previewCache.delete(pageId);
        return null;
    }
    return entry.result;
}

function setCacheEntry(pageId: number, result: PageLinkPreviewResult) {
    if (result.status === 'error') return;
    if (previewCache.size >= MAX_CACHE_ENTRIES) {
        const oldestKey = previewCache.keys().next().value;
        if (oldestKey !== undefined) {
            previewCache.delete(oldestKey);
        }
    }
    const ttl = result.status === 'ok' ? OK_TTL_MS : RESTRICTED_TTL_MS;
    previewCache.set(pageId, { result, expiresAt: Date.now() + ttl });
}

export function invalidatePagePreview(pageId: number): void {
    previewCache.delete(pageId);
}

export function clearPagePreviewCache(): void {
    previewCache.clear();
    inFlightRequests.clear();
}

export async function fetchPagePreview(pageId: number): Promise<PageLinkPreviewResult> {
    if (!Number.isInteger(pageId) || pageId <= 0) {
        return { status: 'restricted' };
    }

    const cached = getCachedPagePreview(pageId);
    if (cached) return cached;

    const pending = inFlightRequests.get(pageId);
    if (pending) return pending;

    const request = fetch(`/docs/${pageId}/preview`, {
        method: 'GET',
        credentials: 'same-origin',
        headers: { Accept: 'application/json' },
    })
        .then(async (response): Promise<PageLinkPreviewResult> => {
            if (response.status === 401 || response.status === 403 || response.status === 404) {
                const restricted: PageLinkPreviewResult = { status: 'restricted' };
                setCacheEntry(pageId, restricted);
                return restricted;
            }
            if (!response.ok) {
                return { status: 'error' };
            }
            const data = (await response.json().catch(() => null)) as PagePreviewDto | null;
            if (!data || typeof data.id !== 'number') {
                return { status: 'error' };
            }
            const result: PageLinkPreviewResult = { status: 'ok', data };
            setCacheEntry(pageId, result);
            return result;
        })
        .catch((): PageLinkPreviewResult => ({ status: 'error' }))
        .finally(() => {
            inFlightRequests.delete(pageId);
        });

    inFlightRequests.set(pageId, request);
    return request;
}
