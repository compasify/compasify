import { useForm } from '@inertiajs/react';
import { useId } from 'react';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Label } from '@/components/ui/label';
import { Switch } from '@/components/ui/switch';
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
        <Card>
            <CardHeader>
                <CardTitle>{t('agentRuntimeSettings.title')}</CardTitle>
                <CardDescription id={`${id}-description`}>
                    {scope === 'project'
                        ? t('agentRuntimeSettings.projectDescription')
                        : t('agentRuntimeSettings.userDescription')}
                </CardDescription>
            </CardHeader>
            <CardContent>
                <form
                    className="flex flex-wrap items-center justify-between gap-4"
                    onSubmit={(event) => {
                        event.preventDefault();
                        if (canEdit && !form.processing && form.data.enabled !== setting.enabled) {
                            form.patch(endpoint, { preserveScroll: true });
                        }
                    }}
                >
                    <div className="flex items-center gap-3">
                        <Switch
                            id={id}
                            aria-describedby={`${id}-description`}
                            checked={form.data.enabled}
                            disabled={!canEdit || form.processing}
                            onCheckedChange={(enabled) => form.setData('enabled', enabled)}
                        />
                        <Label htmlFor={id}>{t('agentRuntimeSettings.enable')}</Label>
                    </div>
                    {canEdit && (
                        <Button
                            type="submit"
                            size="sm"
                            disabled={form.processing || form.data.enabled === setting.enabled}
                        >
                            {t('common.save')}
                        </Button>
                    )}
                    {form.errors.enabled && (
                        <p className="w-full text-sm text-destructive" role="alert">
                            {form.errors.enabled}
                        </p>
                    )}
                </form>
            </CardContent>
        </Card>
    );
}
