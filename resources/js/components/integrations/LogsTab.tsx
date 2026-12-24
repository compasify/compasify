import { AppRunLog } from './ManagedApps';
import { useTranslation } from '@/i18n';
import type { IntegrationDeliveryLogDto, PluginSyncLogDto } from '@/types/integrations';
import { SettingsCard, SettingsEmpty, SettingsTable } from '@/components/settings/SettingsPrimitives';
import { stateLabel } from '@/components/integrations/ConnectionParts';
import { Badge } from '@/components/ui/badge';
import { cn } from '@/lib/utils';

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
            <SettingsCard
                title={t('integrations.logs.syncLogsTitle')}
                count={syncLogs.length > 0 ? syncLogs.length : undefined}
            >
                {syncLogs.length === 0 ? (
                    <SettingsEmpty>{t('integrations.logs.noSyncLogs')}</SettingsEmpty>
                ) : (
                    <SettingsTable>
                        <table>
                            <thead>
                                <tr>
                                    <th>{t('integrations.logs.startedAt')}</th>
                                    <th>{t('integrations.logs.pluginCol')}</th>
                                    <th>{t('integrations.logs.triggerMode')}</th>
                                    <th>{t('integrations.logs.status')}</th>
                                    <th>{t('integrations.logs.usersScanned')}</th>
                                    <th>{t('integrations.logs.createdUpdatedSuspended')}</th>
                                    <th>{t('integrations.logs.groupsSynced')}</th>
                                    <th>{t('integrations.logs.errorMessage')}</th>
                                </tr>
                            </thead>
                            <tbody>
                                {syncLogs.map((log) => (
                                    <tr key={log.id}>
                                        <td className="whitespace-nowrap text-[var(--text-secondary)]">
                                            {new Date(log.started_at).toLocaleString()}
                                        </td>
                                        <td className="whitespace-nowrap">{log.plugin_id}</td>
                                        <td className="whitespace-nowrap">
                                            {log.trigger_mode === 'manual' || log.trigger_mode === 'scheduled'
                                                ? t(`integrations.connections.triggers.${log.trigger_mode}`)
                                                : log.trigger_mode}
                                        </td>
                                        <td>
                                            <Badge variant={statusVariant(log.status)} className="whitespace-nowrap">
                                                {stateLabel(t, log.status)}
                                            </Badge>
                                        </td>
                                        <td className="tabular-nums">{log.users_scanned}</td>
                                        <td className="whitespace-nowrap tabular-nums">
                                            {log.users_created} / {log.users_updated} / {log.users_suspended}
                                        </td>
                                        <td className="tabular-nums">{log.groups_synced}</td>
                                        <ErrorCell message={log.error_message} />
                                    </tr>
                                ))}
                            </tbody>
                        </table>
                    </SettingsTable>
                )}
            </SettingsCard>

            <SettingsCard
                title={t('integrations.logs.deliveryLogsTitle')}
                count={deliveryLogs.length > 0 ? deliveryLogs.length : undefined}
            >
                {deliveryLogs.length === 0 ? (
                    <SettingsEmpty>{t('integrations.logs.noDeliveryLogs')}</SettingsEmpty>
                ) : (
                    <SettingsTable>
                        <table>
                            <thead>
                                <tr>
                                    <th>{t('integrations.logs.startedAt')}</th>
                                    <th>{t('integrations.logs.pluginCol')}</th>
                                    <th>{t('integrations.logs.direction')}</th>
                                    <th>{t('integrations.logs.eventName')}</th>
                                    <th>{t('integrations.logs.statusCode')}</th>
                                    <th>{t('integrations.logs.durationMs')}</th>
                                    <th>{t('integrations.logs.targetUrl')}</th>
                                    <th>{t('integrations.logs.errorMessage')}</th>
                                </tr>
                            </thead>
                            <tbody>
                                {deliveryLogs.map((log) => (
                                    <tr key={log.id}>
                                        <td className="whitespace-nowrap text-[var(--text-secondary)]">
                                            {new Date(log.created_at).toLocaleString()}
                                        </td>
                                        <td className="whitespace-nowrap">{log.plugin_id}</td>
                                        <td className="whitespace-nowrap">
                                            {log.direction === 'inbound' || log.direction === 'outbound'
                                                ? t(`integrations.connections.directions.${log.direction}`)
                                                : log.direction}
                                        </td>
                                        <td className="font-mono text-xs whitespace-nowrap">{log.event_name}</td>
                                        <td>
                                            <Badge
                                                variant={statusVariant(
                                                    log.error_message ? 'error' : 'success',
                                                    log.status_code,
                                                )}
                                            >
                                                {log.status_code ?? stateLabel(t, log.error_message ? 'error' : 'ok')}
                                            </Badge>
                                        </td>
                                        <td className="whitespace-nowrap tabular-nums">
                                            {log.duration_ms !== null ? `${log.duration_ms} ms` : '—'}
                                        </td>
                                        <td
                                            className="max-w-52 truncate font-mono text-xs text-[var(--text-muted)]"
                                            title={log.target_url ?? undefined}
                                        >
                                            {log.target_url || '—'}
                                        </td>
                                        <ErrorCell message={log.error_message} />
                                    </tr>
                                ))}
                            </tbody>
                        </table>
                    </SettingsTable>
                )}
            </SettingsCard>
        </div>
    );
}

function ErrorCell({ message }: { message?: string | null }) {
    return (
        <td
            className={cn('max-w-xs truncate', message ? 'text-[var(--danger-fg)]' : 'text-[var(--text-muted)]')}
            title={message || undefined}
        >
            {message || '—'}
        </td>
    );
}
