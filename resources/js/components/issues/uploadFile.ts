import type { TranslationKey } from '@/i18n';
import { buildUploadHeaders, extractApiError } from '@/lib/http';

type Translate = (key: TranslationKey, params?: Record<string, string | number>) => string;

export type UploadResult = { ok: true; data: Record<string, unknown> } | { ok: false; reason: string };

function megabytes(bytes: number): string {
    return String(Math.round((bytes / (1024 * 1024)) * 10) / 10);
}

/** Uploads one file and explains a failure in words that can be shown to the user. */
export async function uploadFile({
    url,
    field,
    file,
    maxBytes,
    t,
}: {
    url: string;
    field: string;
    file: File;
    maxBytes?: number;
    t: Translate;
}): Promise<UploadResult> {
    if (maxBytes && file.size > maxBytes) {
        return { ok: false, reason: t('issues.uploadTooLarge', { size: megabytes(maxBytes) }) };
    }
    const body = new FormData();
    body.append(field, file);
    try {
        const res = await fetch(url, { method: 'POST', headers: buildUploadHeaders(), body });
        if (res.ok) return { ok: true, data: (await res.json()) as Record<string, unknown> };
        if (res.status === 413) return { ok: false, reason: t('issues.uploadTooLargeForServer') };
        if (res.status === 403) return { ok: false, reason: t('issues.uploadForbidden') };
        const reply: unknown = await res.json().catch(() => null);
        return {
            ok: false,
            reason: res.status === 422 ? extractApiError(reply, t('issues.uploadError')) : t('issues.uploadError'),
        };
    } catch {
        return { ok: false, reason: t('issues.uploadNetworkError') };
    }
}
