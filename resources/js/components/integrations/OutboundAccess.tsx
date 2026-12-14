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
        <div className="space-y-1 rounded-md border bg-muted/30 p-3 [overflow-wrap:anywhere]">
            <p className="font-medium">
                {label} · {t('Outbound HTTPS destinations', 'Đích HTTPS gửi ra ngoài')}
            </p>
            {valid ? (
                <ul className="list-disc space-y-1 pl-5">
                    {rules.map(({ destination, secret_ref }, i) => {
                        const origin = 'config' in destination ? config?.[destination.config.key] : undefined;
                        return (
                            <li key={i}>
                                {'https' in destination ? (
                                    <code dir="ltr">
                                        https://{destination.https.host}:{destination.https.port}
                                    </code>
                                ) : (
                                    <>
                                        {t('Per-installation HTTPS origin', 'Địa chỉ HTTPS theo bản cài')}:{' '}
                                        <code>{destination.config.key}</code>
                                        {config && (
                                            <>
                                                {' '}
                                                ·{' '}
                                                {canonicalOrigin(origin) ? (
                                                    <code dir="ltr">{origin}</code>
                                                ) : (
                                                    t('Not configured', 'Chưa cấu hình')
                                                )}
                                            </>
                                        )}
                                    </>
                                )}
                                {' · '}
                                {secret_ref === null ? (
                                    t('No credential', 'Không gắn thông tin xác thực')
                                ) : (
                                    <>
                                        {t('Host credential key', 'Tên khóa xác thực trên host')}:{' '}
                                        <code>{secret_ref}</code>
                                    </>
                                )}
                            </li>
                        );
                    })}
                </ul>
            ) : (
                <p>{t('Destination details unavailable.', 'Không có thông tin đích hợp lệ.')}</p>
            )}
            {available === false && (
                <p role="status">
                    {t(
                        'Outbound HTTP is not supported here. New access is blocked.',
                        'Chưa hỗ trợ HTTP gửi ra ngoài. Không thể cấp quyền mới.',
                    )}
                </p>
            )}
        </div>
    );
}
