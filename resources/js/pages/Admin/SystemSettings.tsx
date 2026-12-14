import { Head, useForm } from '@inertiajs/react';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Label } from '@/components/ui/label';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';

export default function SystemSettings({ allowSelfServiceOrganizations }: { allowSelfServiceOrganizations: boolean }) {
    const { t, locale } = useTranslation();
    const form = useForm({ allow_self_service_organizations: allowSelfServiceOrganizations });

    function save(event: React.FormEvent) {
        event.preventDefault();
        form.patch('/admin/system-settings');
    }

    return (
        <AppShell>
            <Head title={t('nav.systemSettings')} />
            <h1 className="mb-6 text-2xl font-bold tracking-tight">{t('nav.systemSettings')}</h1>
            <a href="/admin/system-apps" className="mb-5 inline-block font-medium underline">
                {locale === 'vi' ? 'Quản lý phiên bản và chính sách ứng dụng' : 'Manage app releases and policies'}
            </a>
            <Card className="max-w-2xl">
                <CardHeader>
                    <CardTitle>{t('orgs.createOrgTitle')}</CardTitle>
                </CardHeader>
                <CardContent>
                    <form onSubmit={save} className="space-y-4">
                        <div className="flex items-start justify-between gap-4">
                            <div className="space-y-1">
                                <Label htmlFor="allow-self-service-organizations">
                                    {t('orgs.allowSelfServiceOrganizations')}
                                </Label>
                                <p className="text-sm text-[var(--text-muted)]" id="self-service-organizations-help">
                                    {t('orgs.allowSelfServiceOrganizationsHelp')}
                                </p>
                            </div>
                            <Switch
                                id="allow-self-service-organizations"
                                aria-describedby="self-service-organizations-help"
                                checked={form.data.allow_self_service_organizations}
                                onCheckedChange={(checked) => form.setData('allow_self_service_organizations', checked)}
                            />
                        </div>
                        <Button type="submit" disabled={form.processing}>
                            {form.processing ? t('common.saving') : t('common.save')}
                        </Button>
                    </form>
                </CardContent>
            </Card>
        </AppShell>
    );
}
