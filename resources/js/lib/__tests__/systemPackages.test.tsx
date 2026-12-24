import { renderToStaticMarkup } from 'react-dom/server';
import type { ReactNode } from 'react';
import { expect, it, vi } from 'vite-plus/test';
import { PublisherKeyForm } from '@/components/integrations/SystemPackages';
import SystemApps from '@/pages/Admin/SystemApps';
import {
    canTrust,
    canDeploy,
    decisions,
    packageDelta,
    reviewCommand,
    uploadCommand,
    validReason,
    validUpload,
    type PackageEntry,
    type PackageIndex,
} from '../systemPackages';

const session = vi.hoisted(() => ({ admin: true, locale: 'en' }));
vi.mock('@inertiajs/react', () => ({
    usePage: () => ({ props: { auth: { user: { is_super_admin: session.admin } } } }),
    Head: () => null,
    router: { reload: () => {} },
}));
vi.mock('@/layouts/AppShell', () => ({ AppShell: ({ children }: { children: ReactNode }) => children }));
vi.mock('@/i18n', () => ({ useTranslation: () => ({ locale: session.locale }) }));
vi.mock('../http', () => ({ buildJsonHeaders: () => ({}) }));

const key = { publisher: 'acme', public_key: 'a'.repeat(64), revoked: false };
const table = { name: 'cases', columns: [{ name: 'issue_id', reference: 'issue' }] };
const schema = {
    version: 2,
    sdk_version: 1,
    tables: [table, { name: 'runs' }],
    migrations: [{ version: 2, digest: 'b'.repeat(64) }],
};
const manifest = {
    capabilities: ['database:read', 'database:write'],
    database: schema,
    slot: null,
    secrets: [{ key: 'do-not-render' }],
    config: [{ key: 'never-show' }],
};
const entry: PackageEntry = {
    ...key,
    app: 'test-cases',
    version: '2.0.0',
    digest: 'c'.repeat(64),
    state: 'scanned',
    reason: 'awaiting_review',
    channel: 'private',
    scanner: 'scanner-1',
    policy: 'policy-2',
    uploader: 25,
    reviewer: null,
    manifest,
    prior: {
        capabilities: ['database:read', 'kv:read'],
        slot: null,
        database: { ...schema, version: 1, tables: [{ name: 'cases' }, { name: 'history' }], migrations: [] },
    },
};

function page(changes: Partial<PackageEntry> = {}, admin = true, locale = 'en', keys: PackageIndex['keys'] = [key]) {
    session.admin = admin;
    session.locale = locale;
    return renderToStaticMarkup(
        <SystemApps catalog={{ apps: [] }} packages={{ entries: [{ ...entry, ...changes }], keys }} />,
    );
}

it('renders package controls only for the system administrator, never ordinary org admins', () => {
    const html = page({}, false);
    expect(html).not.toContain('Private packages');
    expect(html).not.toContain(key.public_key);
    expect(html).not.toContain(entry.digest);
    expect(html).not.toContain('type="file"');
    expect(html).not.toContain('Upload for review');
    expect(html).not.toContain('Add key');
});

it('requires canonical publisher identity, exact public key and independent verification', () => {
    expect(canTrust('acme-1', key.public_key, true)).toBe(true);
    for (const id of ['-id', '1id', 'id--a', 'id-', 'Acme', 'a'.repeat(65)]) {
        expect(canTrust(id, key.public_key, true)).toBe(false);
    }
    expect(canTrust('acme', 'A'.repeat(64), true)).toBe(false);
    expect(canTrust('acme', key.public_key, false)).toBe(false);
    expect(page()).toContain('Add key');
    const form = renderToStaticMarkup(
        <PublisherKeyForm vi={false} send={() => {}} askConfirm={() => {}} onDone={() => {}} />,
    );
    expect(form).toMatch(/<button[^>]*\sdisabled=""[^>]*>Trust key/);
});

it('bounds the selected file before reading it and encodes only package bytes', async () => {
    expect(validUpload({ name: 'signed.cpk', size: 4194304 })).toBe(true);
    for (const file of [
        { name: 'key.pem', size: 1 },
        { name: 'bad.cpk', size: 0 },
        { name: 'large.cpk', size: 4194305 },
    ]) {
        expect(validUpload(file)).toBe(false);
    }
    await expect(uploadCommand(new File(['not a ZIP'], 'renamed.cpk'))).rejects.toThrow();
    const bytes = new Uint8Array(17001);
    bytes.set([80, 75, 3, 4, 255]);
    bytes[17000] = 127;
    const command = await uploadCommand(new File([bytes], 'sample.cpk'));
    expect(command).toEqual({ action: 'import', cpk: Buffer.from(bytes).toString('base64') });
});

it('pins the scanned version and digest and does not post manifest, actor or runtime controls', () => {
    expect(reviewCommand(entry, [key], 'approve', 'ignored')).toEqual({
        action: 'approve',
        app: entry.app,
        version: entry.version,
        digest: 'sha256:' + entry.digest,
    });
    for (const digest of ['', 'a'.repeat(63), 'sha256:' + entry.digest]) {
        expect(() => reviewCommand({ ...entry, digest }, [key], 'approve')).toThrow();
    }
    for (const keys of [
        [],
        [{ ...key, revoked: true }],
        [{ ...key, publisher: 'other' }],
        [{ ...key, public_key: 'b'.repeat(64) }],
    ]) {
        expect(page({}, true, 'en', keys)).not.toContain('Approve test digest');
        expect(() => reviewCommand(entry, keys, 'approve')).toThrow();
    }
});

it('keeps incomplete or terminal packages closed and never offers deployment', () => {
    const pending = page({ state: 'pending', reason: 'validator_unavailable' });
    expect(pending).toContain('A required check is unavailable');
    expect(pending).toContain('>Rescan<');
    expect(pending).not.toContain('Approve test digest');
    for (const state of ['revoked', 'rejected'] as const) {
        expect(decisions({ ...entry, state }, [key])).toEqual({ rescan: false, reject: false, approve: false });
    }
    const approved = page({ state: 'approved', reviewer: 93, reason: 'runtime_unavailable' });
    expect(approved).toContain('Approved for testing only, cannot be deployed');
    expect(approved).toContain('#93');
    expect(approved).toContain('Runtime unavailable');
    expect(approved).not.toMatch(/>(Install|Deploy|Rollback|Approve test digest|Reject this package)</);
});

it('keeps empty workflow approvals separate from runnable packages and requires new runtime validation in both locales', () => {
    const en = page();
    expect(en).toContain('Only an empty Component');
    expect(en).toContain('no runnable entry point and cannot be deployed or installed');
    expect(en).toContain('scanned and approved again with the runtime validator');
    expect(en).toContain('Approve test digest');
    const vn = page({ state: 'approved', reason: 'runtime_unavailable', reviewer: 93 }, true, 'vi');
    expect(vn).toContain('Chỉ duyệt Component rỗng');
    expect(vn).toContain('không thể triển khai hoặc cài đặt');
    expect(vn).toContain('quét và duyệt lại');
    expect(vn).toContain('Chỉ duyệt mẫu thử, không thể triển khai');
});

it('preserves reviewer rejection text even when it matches a status code', () => {
    const rejected = { state: 'rejected', reviewer: 93, reason: 'awaiting_review' } as const;
    expect(page(rejected)).toContain('Reason: awaiting_review');
    expect(page(rejected, true, 'vi')).toContain('Lý do: awaiting_review');
    expect(page({ ...rejected, reviewer: null, reason: 'verification_failed' })).toContain(
        'Reason: verification_failed',
    );
});

it('limits rejection by UTF-8 bytes and escapes reviewer comments', () => {
    expect(validReason('á'.repeat(128))).toBe(true);
    expect(validReason('á'.repeat(129))).toBe(false);
    expect(() => reviewCommand(entry, [key], 'reject', ' ')).toThrow();
    expect(reviewCommand(entry, [key], 'reject', ' Lý do ')).toEqual({
        action: 'reject',
        app: entry.app,
        version: entry.version,
        digest: 'sha256:' + entry.digest,
        reason: 'Lý do',
    });
    expect(page({ state: 'rejected', reason: 'fix <schema>' })).toContain('fix &lt;schema&gt;');
});

it('shows added, removed and changed permissions and tables with migration evidence, not arbitrary manifest fields', () => {
    expect(packageDelta(entry)).toEqual({
        rights: { added: ['database:write'], removed: ['kv:read'] },
        tables: { added: ['runs'], removed: ['history'] },
        changed: ['cases'],
    });
    const en = page();
    for (const fragment of [
        'Approve test digest',
        'sha256:' + entry.digest,
        key.public_key,
        'scanner-1',
        'policy-2',
        '#25',
        'Added permissions: database:write',
        'Removed permissions: kv:read',
        'Changed tables: cases',
        'issue_id',
        schema.migrations[0].digest,
    ]) {
        expect(en).toContain(fragment);
    }
    expect(en).not.toMatch(/do-not-render|never-show/);
    const vn = page({}, true, 'vi');
    for (const fragment of [
        'Tải lên để duyệt',
        'Quyền bỏ: kv:read',
        'Bảng thêm: runs',
        'Duyệt mã băm mẫu',
        'Chờ xét duyệt',
    ]) {
        expect(vn).toContain(fragment);
    }
});

it('separates runnable Test Cases from the review-only fixture and pins deployment identity', () => {
    const scanned = { ...entry, scanner: 'cpk1-component-v2' };
    expect(page(scanned)).toContain('Approve Component');
    expect(page(scanned)).not.toContain('Approve test digest');
    expect(page(scanned)).not.toContain('>Deploy<');
    const ready = { ...scanned, state: 'approved' as const, reviewer: 99, reason: 'ready_to_deploy' };
    expect(page(ready)).toContain('>Deploy<');
    expect(page(ready, true, 'vi')).toContain('>Triển khai<');
    expect(page(ready, false)).not.toContain('>Deploy<');
    expect(reviewCommand(ready, [key], 'deploy')).toEqual({
        action: 'deploy',
        app: entry.app,
        version: entry.version,
        digest: 'sha256:' + entry.digest,
    });
    for (const changes of [
        { reviewer: null },
        { app: 'other' },
        { scanner: 'cpk1-empty-component-v1' },
        { reason: 'deployed' },
        { reason: 'runtime_unavailable' },
        { policy: '' },
    ]) {
        expect(canDeploy({ ...ready, ...changes }, [key])).toBe(false);
        expect(() => reviewCommand({ ...ready, ...changes }, [key], 'deploy')).toThrow();
    }
    expect(page(ready, true, 'en', [{ ...key, revoked: true }])).not.toContain('>Deploy<');
});

const probeKey = { ...key, publisher: 'compasify' };
const probe: PackageEntry = {
    ...entry,
    app: 'http-probe',
    publisher: 'compasify',
    scanner: 'cpk1-http-v1',
    http_supported: true,
    manifest: {
        ...manifest,
        capabilities: ['http:outbound'],
        database: null,
        outbound: [{ destination: { config: { key: 'endpoint' } }, secret_ref: 'token' }],
    },
    prior: {
        ...manifest,
        capabilities: ['http:outbound'],
        database: null,
        outbound: [{ destination: { https: { host: 'earlier.example.com', port: 443 } }, secret_ref: null }],
    },
};

it('shows prior and submitted HTTPS rules at system review, without tenant values', () => {
    const html = page(probe, true, 'en', [probeKey]);
    expect(html).toContain('https://earlier.example.com:443');
    expect(html).toContain('Per-installation HTTPS origin');
    expect(html).toContain('Host credential key');
    expect(html).toContain('>endpoint<');
    expect(html).toContain('>token<');
    expect(html).not.toMatch(/name="secret:|never-show|do-not-render/);
    expect(html.indexOf('Per-installation HTTPS origin')).toBeLessThan(html.indexOf('Approve Component'));
    expect(page(probe, true, 'vi', [probeKey])).toContain('Đích HTTPS gửi ra ngoài');
    expect(page(probe, false, 'vi', [probeKey])).not.toContain('earlier.example.com');
    expect(canDeploy({ ...probe, state: 'approved', reviewer: 8, reason: 'ready_to_deploy' }, [probeKey])).toBe(true);
});

it('keeps unsupported HTTP packages out of approval and deployment while preserving rejection and rescan', () => {
    const pending = page(
        { ...probe, http_supported: false, reason: 'http_unsupported', state: 'pending' },
        true,
        'vi',
        [probeKey],
    );
    expect(pending).toContain('Chưa hỗ trợ HTTP');
    expect(pending).toContain('Quét lại');
    expect(pending).toContain('Từ chối gói này');
    for (const change of [
        { http_supported: false },
        { http_supported: undefined },
        { app: 'other' },
        { scanner: 'cpk1-component-v2' },
        { manifest: { ...probe.manifest, outbound: [] } },
        { manifest: { ...probe.manifest, capabilities: [] } },
        {
            manifest: {
                ...probe.manifest,
                outbound: [{ destination: { https: { host: '*.example.com', port: 443 } }, secret_ref: null }],
            },
        },
    ]) {
        const item = { ...probe, ...change };
        expect(decisions(item, [probeKey])).toEqual({ approve: false, rescan: true, reject: true });
        expect(() => reviewCommand(item, [probeKey], 'approve')).toThrow('invalid-decision');
        expect(canDeploy({ ...item, state: 'approved', reason: 'ready_to_deploy', reviewer: 9 }, [probeKey])).toBe(
            false,
        );
    }
    expect(decisions({ ...probe, publisher: key.publisher }, [key]).approve).toBe(false);
});
