import { useEffect, useRef, useState } from 'react';
import { Button } from '@/components/ui/button';
import { buildJsonHeaders } from '@/lib/http';
import { local } from '@/lib/managedApps';

type Operation = 'export' | 'purge' | 'drop_schema';
type Props = { request: number; operation: Operation; label: string; vi: boolean; onDone?: () => void };

function downloadExport(request: number, data: unknown) {
    if (!data || Array.isArray(data) || typeof data !== 'object') throw new Error('missing-export');
    const object = URL.createObjectURL(new Blob([JSON.stringify(data)], { type: 'application/json' }));
    const link = document.createElement('a');
    link.href = object;
    link.download = 'test-cases-' + request + '.json';
    link.click();
    window.setTimeout(() => URL.revokeObjectURL(object), 60_000);
}

export function TestCasesRetention({ request, operation, label, vi, onDone }: Props) {
    const t = local(vi);
    const [status, setStatus] = useState<'idle' | 'busy' | 'done' | 'unknown'>('idle');
    const inFlight = useRef<AbortController | null>(null);
    useEffect(() => () => inFlight.current?.abort(), []);
    if (!Number.isSafeInteger(request) || request < 1) return null;
    const names = {
        export: t('Download region JSON', 'Tải JSON vùng dữ liệu'),
        purge: t('Erase this region', 'Xóa vùng dữ liệu này'),
        drop_schema: t('Delete entire shared schema', 'Xóa toàn bộ lược đồ dùng chung'),
    };
    async function run() {
        if (inFlight.current || status !== 'idle') return;
        const scope = label + ' · #' + request;
        const warning = names[operation] + '\n' + scope + '\n';
        const approved =
            operation === 'export'
                ? window.confirm(
                      warning + t('Save private data on this device?', 'Lưu dữ liệu riêng tư trên thiết bị này?'),
                  )
                : window.prompt(
                      warning +
                          t(
                              'Permanent deletion. Type this reference to confirm: ',
                              'Xóa vĩnh viễn. Nhập mã sau để xác nhận: ',
                          ) +
                          scope,
                  ) === scope;
        if (!approved) return;
        setStatus('busy');
        const controller = new AbortController();
        inFlight.current = controller;
        try {
            const response = await fetch('/apps/test-cases/retention', {
                method: 'POST',
                body: JSON.stringify({ request_id: request }),
                headers: buildJsonHeaders(),
                mode: 'same-origin',
                redirect: 'error',
                cache: 'no-store',
                signal: controller.signal,
            });
            if (!response.ok) throw new Error('retention-response');
            const body = await response.json();
            if (body.ok !== true || controller.signal.aborted) throw new Error('retention-unconfirmed');
            if (operation === 'export') downloadExport(request, body.export);
            setStatus('done');
            onDone?.();
        } catch {
            setStatus('unknown');
        }
    }
    return (
        <div className="space-y-2">
            <Button
                type="button"
                size="sm"
                variant={operation === 'export' ? 'outline' : 'destructive'}
                disabled={status !== 'idle'}
                onClick={() => void run()}
            >
                {names[operation]}
            </Button>
            {status === 'unknown' && (
                <p
                    role="alert"
                    className="rounded-md border border-[var(--danger-fg)]/30 bg-[var(--danger-bg)] px-3 py-2 text-xs text-[var(--danger-fg)]"
                >
                    {t('Not confirmed. Reload and check the request.', 'Chưa xác nhận. Tải lại và kiểm tra yêu cầu.')}
                </p>
            )}
            {status === 'done' && (
                <p
                    role="status"
                    className="rounded-md border border-[var(--status-done-fg)]/25 bg-[var(--status-done-bg)] px-3 py-2 text-xs text-[var(--status-done-fg)]"
                >
                    {t('Request complete.', 'Đã xử lý yêu cầu.')}
                </p>
            )}
        </div>
    );
}
