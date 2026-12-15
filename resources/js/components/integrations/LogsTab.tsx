import { AppRunLog } from './ManagedApps';
import { EmptyState } from '@/components/empty/EmptyState';
import { Badge } from '@/components/ui/badge';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { useTranslation } from '@/i18n';
import type { IntegrationDeliveryLogDto, PluginSyncLogDto } from '@/types/integrations';

function statusVariant(status: string, code?: number | null): 'success' | 'warning' | 'danger' | 'default' {
    const s = status.toLowerCase();
    if (s === 'success' || s === 'completed' || (typeof code === 'number' && code >= 200 && code < 300)) {
        return 'success';
    }
    if (s === 'partial' || s === 'warning' || s === 'running') {
        return 'warning';
    }
    if (s === 'failed' || s === 'error' || (typeof code === 'number' && code >= 400)) {
        return 'danger';
    }
    return 'default';
}

export function LogsTab({
    org,
    syncLogs,
    deliveryLogs,
}: {
    org: number;
    syncLogs: PluginSyncLogDto[];
    deliveryLogs: IntegrationDeliveryLogDto[];
}) {
    const { t } = useTranslation();

    return (
        <div className="space-y-6" data-testid="hub-logs-panel">
            <AppRunLog key={org} org={org} />
            {/* Directory & Plugin Sync Logs */}
            <Card>
                <CardHeader className="pb-3">
                    <CardTitle className="text-base">{t('integrations.logs.syncLogsTitle')}</CardTitle>
                </CardHeader>
                <CardContent>
                    {syncLogs.length === 0 ? (
                        <EmptyState
                            variant="audit"
                            title={t('integrations.logs.syncLogsTitle')}
                            description={t('integrations.logs.noSyncLogs')}
                        />
                    ) : (
                        <div className="overflow-x-auto rounded-md border border-[var(--border-default)]">
                            <table className="w-full text-left text-xs">
                                <thead className="border-b border-[var(--border-default)] bg-[var(--bg-subtle)] text-[10px] uppercase text-[var(--text-muted)]">
                                    <tr>
                                        <th className="px-3 py-2">{t('integrations.logs.startedAt')}</th>
                                        <th className="px-3 py-2">{t('integrations.logs.pluginCol')}</th>
                                        <th className="px-3 py-2">{t('integrations.logs.triggerMode')}</th>
                                        <th className="px-3 py-2">{t('integrations.logs.status')}</th>
                                        <th className="px-3 py-2">{t('integrations.logs.usersScanned')}</th>
                                        <th className="px-3 py-2">{t('integrations.logs.createdUpdatedSuspended')}</th>
                                        <th className="px-3 py-2">{t('integrations.logs.groupsSynced')}</th>
                                        <th className="px-3 py-2">{t('integrations.logs.errorMessage')}</th>
                                    </tr>
                                </thead>
                                <tbody className="divide-y divide-[var(--border-subtle)]">
                                    {syncLogs.map((log) => (
                                        <tr key={log.id}>
                                            <td className="px-3 py-2 whitespace-nowrap text-[var(--text-muted)]">
                                                {new Date(log.started_at).toLocaleString()}
                                            </td>
                                            <td className="px-3 py-2 font-mono">{log.plugin_id}</td>
                                            <td className="px-3 py-2">{log.trigger_mode}</td>
                                            <td className="px-3 py-2">
                                                <Badge variant={statusVariant(log.status)} className="text-[10px]">
                                                    {log.status}
                                                </Badge>
                                            </td>
                                            <td className="px-3 py-2 font-mono">{log.users_scanned}</td>
                                            <td className="px-3 py-2 font-mono">
                                                {log.users_created} / {log.users_updated} / {log.users_suspended}
                                            </td>
                                            <td className="px-3 py-2 font-mono">{log.groups_synced}</td>
                                            <td className="px-3 py-2 text-[var(--danger-fg)] max-w-xs truncate">
                                                {log.error_message || '—'}
                                            </td>
                                        </tr>
                                    ))}
                                </tbody>
                            </table>
                        </div>
                    )}
                </CardContent>
            </Card>

            {/* Integration Delivery Logs */}
            <Card>
                <CardHeader className="pb-3">
                    <CardTitle className="text-base">{t('integrations.logs.deliveryLogsTitle')}</CardTitle>
                </CardHeader>
                <CardContent>
                    {deliveryLogs.length === 0 ? (
                        <EmptyState
                            variant="audit"
                            title={t('integrations.logs.deliveryLogsTitle')}
                            description={t('integrations.logs.noDeliveryLogs')}
                        />
                    ) : (
                        <div className="overflow-x-auto rounded-md border border-[var(--border-default)]">
                            <table className="w-full text-left text-xs">
                                <thead className="border-b border-[var(--border-default)] bg-[var(--bg-subtle)] text-[10px] uppercase text-[var(--text-muted)]">
                                    <tr>
                                        <th className="px-3 py-2">{t('integrations.logs.startedAt')}</th>
                                        <th className="px-3 py-2">{t('integrations.logs.pluginCol')}</th>
                                        <th className="px-3 py-2">{t('integrations.logs.direction')}</th>
                                        <th className="px-3 py-2">{t('integrations.logs.eventName')}</th>
                                        <th className="px-3 py-2">{t('integrations.logs.statusCode')}</th>
                                        <th className="px-3 py-2">{t('integrations.logs.durationMs')}</th>
                                        <th className="px-3 py-2">{t('integrations.logs.targetUrl')}</th>
                                        <th className="px-3 py-2">{t('integrations.logs.errorMessage')}</th>
                                    </tr>
                                </thead>
                                <tbody className="divide-y divide-[var(--border-subtle)]">
                                    {deliveryLogs.map((log) => (
                                        <tr key={log.id}>
                                            <td className="px-3 py-2 whitespace-nowrap text-[var(--text-muted)]">
                                                {new Date(log.created_at).toLocaleString()}
                                            </td>
                                            <td className="px-3 py-2 font-mono">{log.plugin_id}</td>
                                            <td className="px-3 py-2">
                                                <Badge variant="outline" className="text-[10px]">
                                                    {log.direction}
                                                </Badge>
                                            </td>
                                            <td className="px-3 py-2 font-mono">{log.event_name}</td>
                                            <td className="px-3 py-2">
                                                <Badge
                                                    variant={statusVariant(
                                                        log.error_message ? 'error' : 'success',
                                                        log.status_code,
                                                    )}
                                                    className="font-mono text-[10px]"
                                                >
                                                    {log.status_code ?? (log.error_message ? 'ERR' : 'OK')}
                                                </Badge>
                                            </td>
                                            <td className="px-3 py-2 font-mono">
                                                {log.duration_ms !== null ? `${log.duration_ms}ms` : '—'}
                                            </td>
                                            <td className="px-3 py-2 font-mono max-w-[200px] truncate text-[var(--text-muted)]">
                                                {log.target_url || '—'}
                                            </td>
                                            <td className="px-3 py-2 text-[var(--danger-fg)] max-w-xs truncate">
                                                {log.error_message || '—'}
                                            </td>
                                        </tr>
                                    ))}
                                </tbody>
                            </table>
                        </div>
                    )}
                </CardContent>
            </Card>
        </div>
    );
}
