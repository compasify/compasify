import { AlertTriangle, Globe, KeyRound } from 'lucide-react';
import { canonicalOrigin, declaredDestination, requestsHttp } from '@/lib/appHttp';
import { local } from '@/lib/managedApps';
import type { HttpDestination, Registration } from '@/types/integrations';

type AccessProps = {
    vi: boolean;
    label: string;
    rights: string[];
    rules?: HttpDestination[];
    available?: boolean;
    config?: Registration['config'];
};

export function OutboundAccess({ vi, label, rights, rules, available, config }: AccessProps) {
    if (!requestsHttp(rights, rules)) return null;
    const t = local(vi);
    const valid = Array.isArray(rules) && rules.length > 0 && rules.length <= 32 && rules.every(declaredDestination);
    return (
        <div className="space-y-2 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3 text-xs [overflow-wrap:anywhere]">
            <p className="flex items-center gap-1.5 font-medium text-[var(--text-primary)]">
                <Globe className="size-3.5 shrink-0 text-[var(--accent-fg)]" />
                <span>
                    {label} · {t('Outbound HTTPS destinations', 'Đích HTTPS gửi ra ngoài')}
                </span>
            </p>
            {valid ? (
                <ul className="space-y-1.5 text-[var(--text-secondary)]">
                    {rules.map(({ destination, secret_ref }, i) => {
                        const origin = 'config' in destination ? config?.[destination.config.key] : undefined;
                        return (
                            <li
                                key={i}
                                className="flex flex-wrap items-center gap-x-1.5 gap-y-1 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2.5 py-1.5"
                            >
                                {'https' in destination ? (
                                    <code
                                        dir="ltr"
                                        className="rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 font-mono text-[11px] text-[var(--text-primary)]"
                                    >
                                        https://{destination.https.host}:{destination.https.port}
                                    </code>
                                ) : (
                                    <span>
                                        {t('Per-installation HTTPS origin', 'Địa chỉ HTTPS theo bản cài')}:{' '}
                                        <code className="rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 font-mono text-[11px] text-[var(--text-primary)]">
                                            {destination.config.key}
                                        </code>
                                        {config && (
                                            <>
                                                {' '}
                                                ·{' '}
                                                {canonicalOrigin(origin) ? (
                                                    <code
                                                        dir="ltr"
                                                        className="rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 font-mono text-[11px] text-[var(--text-primary)]"
                                                    >
                                                        {origin}
                                                    </code>
                                                ) : (
                                                    <span className="text-[var(--text-muted)]">
                                                        {t('Not configured', 'Chưa cấu hình')}
                                                    </span>
                                                )}
                                            </>
                                        )}
                                    </span>
                                )}
                                <span className="text-[var(--text-muted)]">·</span>
                                {secret_ref === null ? (
                                    <span className="text-[var(--text-muted)]">
                                        {t('No credential', 'Không gắn thông tin xác thực')}
                                    </span>
                                ) : (
                                    <span className="inline-flex items-center gap-1">
                                        <KeyRound className="size-3 shrink-0 text-[var(--text-muted)]" />
                                        {t('Host credential key', 'Tên khóa xác thực trên host')}:{' '}
                                        <code className="rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 font-mono text-[11px] text-[var(--text-primary)]">
                                            {secret_ref}
                                        </code>
                                    </span>
                                )}
                            </li>
                        );
                    })}
                </ul>
            ) : (
                <p className="text-[var(--text-muted)]">
                    {t('Destination details unavailable.', 'Không có thông tin đích hợp lệ.')}
                </p>
            )}
            {available === false && (
                <p
                    role="status"
                    className="flex items-start gap-2 rounded-md border border-[var(--warning-fg)]/25 bg-[var(--warning-bg)] px-3 py-2 text-xs text-[var(--warning-fg)]"
                >
                    <AlertTriangle className="mt-0.5 size-3.5 shrink-0" />
                    <span>
                        {t(
                            'Outbound HTTP is not supported here. New access is blocked.',
                            'Chưa hỗ trợ HTTP gửi ra ngoài. Không thể cấp quyền mới.',
                        )}
                    </span>
                </p>
            )}
        </div>
    );
}
