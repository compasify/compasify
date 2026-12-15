import { Head, router, useForm } from '@inertiajs/react';
import { useState } from 'react';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Label } from '@/components/ui/label';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import { local } from '@/lib/managedApps';

export function DevelopmentSetting({
    vi,
    available = false,
    enabled = false,
}: {
    vi: boolean;
    available?: boolean;
    enabled?: boolean;
}) {
    const t = local(vi);
    const [pending, setPending] = useState(false);
    const [failed, setFailed] = useState(false);
    function change(allow: boolean) {
        if (pending || (allow && available !== true)) return;
        if (
            allow &&
            !window.confirm(
                t(
                    'Allow unsigned test builds? They skip signature review. Running compasify migrate also prepares isolated schemas for local self-builds.',
                    'Cho phép gói thử chưa ký? Các gói này bỏ qua duyệt chữ ký. Lệnh compasify migrate cũng sẽ tạo lược đồ thử riêng cho bản tự dựng.',
                ),
            )
        )
            return;
        setPending(true);
        setFailed(false);
        router.patch(
            '/admin/system-settings',
            { allow_development_packages: allow },
            {
                preserveScroll: true,
                onError: () => setFailed(true),
                onFinish: () => setPending(false),
            },
        );
    }
    return (
        <Card className="mt-4 max-w-2xl">
            <CardHeader>
                <CardTitle>{t('App development', 'Phát triển ứng dụng')}</CardTitle>
            </CardHeader>
            <CardContent>
                <div className="flex items-start justify-between gap-4">
                    <div className="space-y-1">
                        <Label htmlFor="allow-development-packages">
                            {t('Allow unsigned development packages', 'Cho phép gói phát triển chưa ký')}
                        </Label>
                        <p id="development-packages-help" className="text-sm text-[var(--text-muted)]">
                            {available === true
                                ? t(
                                      'Off by default. System Admins can target one organization per test build. Uploads and previews require Wasm support. Test data stays separate from releases. Never available in production.',
                                      'Mặc định tắt. Mỗi bản thử dành cho một tổ chức do quản trị viên hệ thống chọn. Tải lên và xem thử cần bật Wasm. Dữ liệu thử tách khỏi bản phát hành. Không dùng trên môi trường chính thức.',
                                  )
                                : t(
                                      'Unavailable on this server. Requires a local or test debug build. Never available in production.',
                                      'Máy chủ này không hỗ trợ. Chỉ dùng trên bản debug cục bộ hoặc thử nghiệm, không dùng trên môi trường chính thức.',
                                  )}
                        </p>
                    </div>
                    <Switch
                        id="allow-development-packages"
                        aria-describedby="development-packages-help"
                        checked={enabled === true}
                        onCheckedChange={change}
                        disabled={pending || (available !== true && enabled !== true)}
                    />
                </div>
                {failed && (
                    <p role="alert">
                        {t(
                            'Could not save. Reload to confirm the setting.',
                            'Không thể lưu. Tải lại để kiểm tra cài đặt.',
                        )}
                    </p>
                )}
            </CardContent>
        </Card>
    );
}

export default function SystemSettings({
    allowSelfServiceOrganizations,
    allowDevelopmentPackages,
    developmentAvailable,
}: {
    allowSelfServiceOrganizations: boolean;
    allowDevelopmentPackages?: boolean;
    developmentAvailable?: boolean;
}) {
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
            <DevelopmentSetting
                vi={locale === 'vi'}
                available={developmentAvailable}
                enabled={allowDevelopmentPackages}
            />
        </AppShell>
    );
}
