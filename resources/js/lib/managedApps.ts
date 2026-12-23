import { canonicalOrigin } from '@/lib/appHttp';
import { buildJsonHeaders } from '@/lib/http';
import type { AppCatalog, AppField, AppRegion, ManagedApp } from '@/types/integrations';

export async function sendAppCommand(path: string, body: unknown) {
    const response = await fetch(path, {
        method: 'POST',
        redirect: 'error',
        headers: buildJsonHeaders(),
        body: JSON.stringify(body),
    });
    if (!response.ok || (await response.json()).ok !== true) throw new Error('app-command');
}

export function tenantPayload(data: AppCatalog, a: ManagedApp, change: Record<string, unknown>) {
    return {
        app: a.app,
        organization_id: data.organization_id,
        project_id: data.project_id,
        catalog_revision: a.catalog_revision,
        org_revision: a.org_revision,
        revision: a.revision,
        change,
    };
}

/** A read-only import source whose only setting is the administrator's confirmation of the server. */
export function isOneStepSyncApp(a: ManagedApp) {
    const release = a.current ?? a.offered;
    return Boolean(
        a.sync &&
        release?.ready &&
        !a.inherited &&
        !a.blocked &&
        !a.required &&
        !a.binding?.enabled &&
        release.secrets.length === 0 &&
        release.grants.join() === 'sync:read' &&
        release.config.map((field) => field.key).join() === 'source_verified',
    );
}

/** Installs, confirms and enables such a source; every step still passes the server's own checks. */
export async function turnOnSyncApp(path: string, org: number, project: number | null, app: string) {
    const url = `${path}?organization_id=${org}${project === null ? '' : `&project_id=${project}`}`;
    for (let step = 0; step < 4; step += 1) {
        const response = await fetch(url, { headers: buildJsonHeaders(), cache: 'no-store', redirect: 'error' });
        if (!response.ok) throw new Error('catalog');
        const data: AppCatalog = await response.json();
        const current = data.apps.find((a) => a.app === app);
        if (current?.binding?.enabled) return;
        if (!current || !isOneStepSyncApp(current)) throw new Error('app-state');
        const change = !current.binding
            ? { action: 'install', restore: null }
            : current.complete
              ? { action: 'enable' }
              : {
                    action: 'configure',
                    settings: {
                        config: { source_verified: true },
                        secrets: {},
                        grants: ['sync:read'],
                        activate_required: false,
                    },
                };
        await sendAppCommand(path, tenantPayload(data, current, change));
    }
    throw new Error('app-state');
}

export function regionClaim({ id, revision, records }: AppRegion) {
    return { id, revision, records };
}

export function fieldValue(field: AppField, raw: string) {
    if (raw === '') return undefined;
    if (field.kind === 'https_origin' && !canonicalOrigin(raw)) throw new Error('invalid-origin');
    if (field.kind === 'boolean') return raw === 'true';
    if (field.kind !== 'int64') return raw;
    const value = Number(raw);
    if (!Number.isSafeInteger(value) || !/^[-]?\d+$/.test(raw)) throw new Error('invalid-int');
    return value;
}

// Omission keeps an existing binding. Never read secrets from server data, even as defaults.
export function credentialChanges(fields: { key: string }[], values: FormData) {
    const changes: Record<string, string | null> = {};
    for (const { key } of fields) {
        const value = values.get('secret:' + key);
        if (values.has('clear:' + key)) {
            if (value) throw new Error('conflicting-secret');
            changes[key] = null;
        } else if (typeof value === 'string' && value) changes[key] = value;
    }
    return changes;
}

export const local = (vi: boolean) => (en: string, vn: string) => (vi ? vn : en);

export function releaseState(value: string, vi: boolean) {
    const t = local(vi);
    const labels: Record<string, string> = {
        approved: t('Approved', 'Đã duyệt'),
        deploying: t('Deploying', 'Đang triển khai'),
        ready: t('Ready', 'Sẵn sàng'),
        failed: t('Failed', 'Lỗi'),
        revoked: t('Revoked', 'Đã thu hồi'),
        attached: t('Attached', 'Đang dùng'),
        retained: t('Retained', 'Được giữ lại'),
        purging: t('Purge pending', 'Đang chờ xóa'),
        locked: t('Locked', 'Đã khóa'),
        export: t('Export requested', 'Đã yêu cầu xuất'),
        purge: t('Purge requested', 'Đã yêu cầu xóa'),
        queued: t('Queued', 'Đang chờ'),
        running: t('Running', 'Đang chạy'),
        cancelled: t('Cancelled', 'Đã hủy'),
        expired: t('Expired', 'Hết hạn'),
        ok: t('Completed', 'Hoàn tất'),
        error: t('Error', 'Lỗi'),
        default: t('Default', 'Mặc định'),
        required: t('Required', 'Bắt buộc'),
        detach: t('Detach', 'Chuyển thành bản thường'),
        uninstall: t('Uninstall', 'Gỡ'),
        independent: t('Independent', 'Bản riêng'),
        blocked: t('Blocked', 'Đã chặn'),
    };
    return labels[value] ?? value;
}
