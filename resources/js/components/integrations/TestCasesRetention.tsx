import { useEffect, useRef, useState } from 'react';
import {
    AlertDialog,
    AlertDialogAction,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
} from '@/components/ui/alert-dialog';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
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
    const [confirmOpen, setConfirmOpen] = useState(false);
    const [confirmInput, setConfirmInput] = useState('');
    const inFlight = useRef<AbortController | null>(null);
    useEffect(() => () => inFlight.current?.abort(), []);
    if (!Number.isSafeInteger(request) || request < 1) return null;
    const names = {
        export: t('Download region JSON', 'Tải JSON vùng dữ liệu'),
        purge: t('Erase this region', 'Xóa vùng dữ liệu này'),
        drop_schema: t('Delete entire shared schema', 'Xóa toàn bộ lược đồ dùng chung'),
    };
    const scope = label + ' · #' + request;
    const requiresText = operation !== 'export';
    const description =
        operation === 'export'
            ? scope + '\n' + t('Save private data on this device?', 'Lưu dữ liệu riêng tư trên thiết bị này?')
            : scope +
              '\n' +
              t('Permanent deletion. Type this reference to confirm: ', 'Xóa vĩnh viễn. Nhập mã sau để xác nhận: ') +
              scope;

    function openConfirm() {
        if (inFlight.current || status !== 'idle') return;
        setConfirmInput('');
        setConfirmOpen(true);
    }

    async function run() {
        if (inFlight.current || status !== 'idle') return;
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
                onClick={openConfirm}
            >
                {names[operation]}
            </Button>
            <AlertDialog
                open={confirmOpen}
                onOpenChange={(open) => {
                    setConfirmOpen(open);
                    if (!open) setConfirmInput('');
                }}
            >
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{names[operation]}</AlertDialogTitle>
                        <AlertDialogDescription className="whitespace-pre-line">{description}</AlertDialogDescription>
                    </AlertDialogHeader>
                    {requiresText && (
                        <Input
                            autoComplete="off"
                            spellCheck={false}
                            placeholder={scope}
                            value={confirmInput}
                            onChange={(e) => setConfirmInput(e.target.value)}
                        />
                    )}
                    <AlertDialogFooter>
                        <AlertDialogCancel>{t('Cancel', 'Hủy')}</AlertDialogCancel>
                        <AlertDialogAction
                            variant={requiresText ? 'destructive' : 'default'}
                            disabled={requiresText && confirmInput !== scope}
                            onClick={() => {
                                if (requiresText && confirmInput !== scope) return;
                                setConfirmOpen(false);
                                setConfirmInput('');
                                void run();
                            }}
                        >
                            {names[operation]}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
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
