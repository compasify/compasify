import { useForm } from '@inertiajs/react';
import { Bot } from 'lucide-react';
import { useId } from 'react';
import { SettingsCard, SettingsSaveBar, SettingsToggle } from '@/components/settings/SettingsPrimitives';
import { useTranslation } from '@/i18n';

export type AgentRuntimeSetting = {
    available: boolean;
    enabled: boolean;
};

export function AgentRuntimePreference({
    setting,
    scope,
    endpoint,
    canEdit = true,
}: {
    setting: AgentRuntimeSetting;
    scope: 'project' | 'user';
    endpoint: string;
    canEdit?: boolean;
}) {
    const { t } = useTranslation();
    const id = useId();
    const form = useForm({ enabled: setting.enabled });

    if (!setting.available) return null;

    return (
        <form
            onSubmit={(event) => {
                event.preventDefault();
                if (canEdit && !form.processing && form.data.enabled !== setting.enabled) {
                    form.patch(endpoint, { preserveScroll: true });
                }
            }}
        >
            <SettingsCard>
                <SettingsToggle
                    id={id}
                    icon={Bot}
                    label={t('agentRuntimeSettings.enable')}
                    description={
                        scope === 'project'
                            ? t('agentRuntimeSettings.projectDescription')
                            : t('agentRuntimeSettings.userDescription')
                    }
                    checked={form.data.enabled}
                    disabled={!canEdit || form.processing}
                    onCheckedChange={(enabled) => form.setData('enabled', enabled)}
                    className="border-t-0"
                >
                    {form.errors.enabled && (
                        <p className="text-xs text-[var(--danger-fg)]" role="alert">
                            {form.errors.enabled}
                        </p>
                    )}
                </SettingsToggle>
                {canEdit && (
                    <SettingsSaveBar
                        dirty={form.data.enabled !== setting.enabled}
                        processing={form.processing}
                        onDiscard={() => form.setData('enabled', setting.enabled)}
                    />
                )}
            </SettingsCard>
        </form>
    );
}
