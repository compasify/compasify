import { router } from '@inertiajs/react';
import { AlertTriangle, FlaskConical, ShieldAlert } from 'lucide-react';
import { useState } from 'react';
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
import { Badge } from '@/components/ui/badge';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Label } from '@/components/ui/label';
import { Switch } from '@/components/ui/switch';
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
    const [confirmOpen, setConfirmOpen] = useState(false);

    function commit(allow: boolean) {
        if (pending || (allow && available !== true)) return;
        setPending(true);
        setFailed(false);
        router.patch(
            '/admin/system-settings',
            { allow_development_packages: allow },
            {
                preserveScroll: true,
                preserveState: true,
                onError: () => setFailed(true),
                onFinish: () => setPending(false),
            },
        );
    }

    function handleToggle(allow: boolean) {
        if (pending || (allow && available !== true)) return;
        if (allow) {
            setConfirmOpen(true);
            return;
        }
        commit(false);
    }

    return (
        <>
            <Card>
                <CardHeader>
                    <div className="flex flex-wrap items-center justify-between gap-2">
                        <CardTitle className="flex items-center gap-2 text-base">
                            <FlaskConical className="size-4 text-[var(--accent-fg)]" />
                            <span>{t('App development', 'Phát triển ứng dụng')}</span>
                        </CardTitle>
                        <Badge variant={available === true ? 'warning' : 'default'}>
                            {available === true
                                ? t('Debug build', 'Bản debug')
                                : t('Production locked', 'Khóa trên Production')}
                        </Badge>
                    </div>
                    <CardDescription>
                        {t(
                            'Control whether local unsigned test builds can be loaded onto this instance.',
                            'Kiểm soát việc cho phép nạp các gói thử nghiệm cục bộ chưa ký trên máy chủ này.',
                        )}
                    </CardDescription>
                </CardHeader>

                <CardContent className="space-y-4">
                    <div className="flex items-start justify-between gap-4 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
                        <div className="space-y-1">
                            <Label
                                htmlFor="allow-development-packages"
                                className="text-sm font-medium text-[var(--text-primary)]"
                            >
                                {t('Allow unsigned development packages', 'Cho phép gói phát triển chưa ký')}
                            </Label>
                            <p
                                id="development-packages-help"
                                className="text-xs leading-relaxed text-[var(--text-muted)]"
                            >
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
                            onCheckedChange={handleToggle}
                            disabled={pending || (available !== true && enabled !== true)}
                        />
                    </div>

                    {enabled === true && (
                        <div className="flex items-start gap-2.5 rounded-md border border-[var(--warning-fg)]/25 bg-[var(--warning-bg)] px-3.5 py-2.5 text-xs text-[var(--warning-fg)]">
                            <AlertTriangle className="mt-0.5 size-4 shrink-0" />
                            <span>
                                {t(
                                    'Unsigned development package intake is currently active. Disable this setting when local testing is finished.',
                                    'Chế độ cho phép gói phát triển chưa ký đang bật. Hãy tắt lại sau khi hoàn tất thử nghiệm cục bộ.',
                                )}
                            </span>
                        </div>
                    )}

                    {failed && (
                        <div
                            role="alert"
                            className="flex items-start gap-2 rounded-md border border-[var(--danger-fg)]/30 bg-[var(--danger-bg)] px-3.5 py-2.5 text-xs text-[var(--danger-fg)]"
                        >
                            <ShieldAlert className="mt-0.5 size-4 shrink-0" />
                            <span>
                                {t(
                                    'Could not save. Reload to confirm the setting.',
                                    'Không thể lưu. Tải lại để kiểm tra cài đặt.',
                                )}
                            </span>
                        </div>
                    )}
                </CardContent>
            </Card>

            <AlertDialog open={confirmOpen} onOpenChange={setConfirmOpen}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>
                            {t('Allow unsigned development packages?', 'Cho phép gói phát triển chưa ký?')}
                        </AlertDialogTitle>
                        <AlertDialogDescription>
                            {t(
                                'Allow unsigned test builds? They skip signature review. Running compasify migrate also prepares isolated schemas for local self-builds.',
                                'Cho phép gói thử chưa ký? Các gói này bỏ qua duyệt chữ ký. Lệnh compasify migrate cũng sẽ tạo lược đồ thử riêng cho bản tự dựng.',
                            )}
                        </AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel>{t('Cancel', 'Hủy')}</AlertDialogCancel>
                        <AlertDialogAction
                            onClick={() => {
                                setConfirmOpen(false);
                                commit(true);
                            }}
                        >
                            {t('Enable unsigned packages', 'Bật gói chưa ký')}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </>
    );
}
