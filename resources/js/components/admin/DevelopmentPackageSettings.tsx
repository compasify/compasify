import { router } from '@inertiajs/react';
import { FlaskConical, ShieldAlert } from 'lucide-react';
import { useState } from 'react';
import { SettingsCard, SettingsNote, SettingsToggle } from '@/components/settings/SettingsPrimitives';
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
            <SettingsCard>
                <SettingsToggle
                    id="allow-development-packages"
                    icon={FlaskConical}
                    label={t('Allow unsigned development packages', 'Cho phép gói phát triển chưa ký')}
                    badges={
                        <Badge variant={available === true ? 'warning' : 'default'}>
                            {available === true
                                ? t('Debug build', 'Bản debug')
                                : t('Production locked', 'Khóa trên Production')}
                        </Badge>
                    }
                    description={
                        available === true
                            ? t(
                                  'System Admins can target one organization per test build. Uploads and previews require Wasm support. Test data stays separate from releases. Turn this off when local testing is finished.',
                                  'Mỗi bản thử dành cho một tổ chức do quản trị viên hệ thống chọn. Tải lên và xem thử cần bật Wasm. Dữ liệu thử tách khỏi bản phát hành. Hãy tắt sau khi thử nghiệm cục bộ xong.',
                              )
                            : t(
                                  'Unavailable on this server. Requires a local or test debug build. Never available in production.',
                                  'Máy chủ này không hỗ trợ. Chỉ dùng trên bản debug cục bộ hoặc thử nghiệm, không dùng trên môi trường chính thức.',
                              )
                    }
                    checked={enabled === true}
                    onCheckedChange={handleToggle}
                    disabled={pending || (available !== true && enabled !== true)}
                    className="border-t-0"
                >
                    {failed && (
                        <SettingsNote icon={ShieldAlert} tone="danger" role="alert">
                            {t(
                                'Could not save. Reload to confirm the setting.',
                                'Không thể lưu. Tải lại để kiểm tra cài đặt.',
                            )}
                        </SettingsNote>
                    )}
                </SettingsToggle>
            </SettingsCard>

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
