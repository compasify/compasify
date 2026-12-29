import { router, useForm } from '@inertiajs/react';
import { useState } from 'react';
import { SettingsField } from '@/components/settings/SettingsPrimitives';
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
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { useTranslation } from '@/i18n';

export interface OrganizationLifecycle {
    id: number;
    name: string;
    disabled_at?: string | null;
    deletion_due_at?: string | null;
}

/** Disable, enable and delete, for the people allowed to do so. */
export function OrganizationLifecycleActions({
    organization,
    graceDays,
}: {
    organization: OrganizationLifecycle;
    graceDays: number;
}) {
    const { t } = useTranslation();
    const [dialog, setDialog] = useState<'disable' | 'delete' | null>(null);
    const [busy, setBusy] = useState(false);
    const form = useForm({ name: '' });
    const base = `/organizations/${organization.id}`;
    const send = { preserveScroll: true, onStart: () => setBusy(true), onFinish: () => setBusy(false) };

    const closeDialog = () => {
        setDialog(null);
        form.reset();
        form.clearErrors();
    };

    const submitDeletion = (e: React.FormEvent) => {
        e.preventDefault();
        form.post(`${base}/deletion`, { preserveScroll: true, onSuccess: closeDialog });
    };

    return (
        <div className="flex items-center gap-2">
            {organization.disabled_at ? (
                <Button
                    type="button"
                    size="sm"
                    variant="outline"
                    disabled={busy}
                    onClick={() => router.delete(`${base}/disablement`, send)}
                >
                    {t(organization.deletion_due_at ? 'orgs.lifecycle.restore' : 'orgs.lifecycle.enable')}
                </Button>
            ) : (
                <Button type="button" size="sm" variant="outline" disabled={busy} onClick={() => setDialog('disable')}>
                    {t('orgs.lifecycle.disable')}
                </Button>
            )}
            {!organization.deletion_due_at && (
                <Button
                    type="button"
                    size="sm"
                    variant="destructive"
                    disabled={busy}
                    onClick={() => setDialog('delete')}
                >
                    {t('common.delete')}
                </Button>
            )}

            <AlertDialog open={dialog === 'disable'} onOpenChange={(open) => !open && closeDialog()}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle className="wrap-anywhere">
                            {t('orgs.lifecycle.disableTitle', { name: organization.name })}
                        </AlertDialogTitle>
                        <AlertDialogDescription>{t('orgs.lifecycle.disableDescription')}</AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction onClick={() => router.post(`${base}/disablement`, {}, send)}>
                            {t('orgs.lifecycle.disable')}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>

            <AlertDialog open={dialog === 'delete'} onOpenChange={(open) => !open && closeDialog()}>
                <AlertDialogContent>
                    <form onSubmit={submitDeletion} className="grid gap-4">
                        <AlertDialogHeader>
                            <AlertDialogTitle className="wrap-anywhere">
                                {t('orgs.lifecycle.deleteTitle', { name: organization.name })}
                            </AlertDialogTitle>
                            <AlertDialogDescription>
                                {t('orgs.lifecycle.deleteDescription', { days: graceDays })}
                            </AlertDialogDescription>
                        </AlertDialogHeader>
                        <SettingsField
                            id={`delete-org-${organization.id}`}
                            label={t('orgs.lifecycle.confirmName', { name: organization.name })}
                            error={form.errors.name}
                        >
                            <Input
                                id={`delete-org-${organization.id}`}
                                value={form.data.name}
                                onChange={(e) => form.setData('name', e.target.value)}
                                autoComplete="off"
                            />
                        </SettingsField>
                        <AlertDialogFooter>
                            <AlertDialogCancel type="button">{t('common.cancel')}</AlertDialogCancel>
                            <Button
                                type="submit"
                                variant="destructive"
                                disabled={form.processing || form.data.name.trim() !== organization.name.trim()}
                            >
                                {t('orgs.lifecycle.deleteAction')}
                            </Button>
                        </AlertDialogFooter>
                    </form>
                </AlertDialogContent>
            </AlertDialog>
        </div>
    );
}

export function OrganizationStatusBadge({ organization }: { organization: OrganizationLifecycle }) {
    const { t, locale } = useTranslation();
    if (organization.deletion_due_at) {
        const date = new Date(organization.deletion_due_at).toLocaleDateString(locale === 'vi' ? 'vi-VN' : 'en-US');
        return <Badge variant="danger">{t('orgs.lifecycle.deletedOn', { date })}</Badge>;
    }
    return organization.disabled_at ? <Badge variant="warning">{t('orgs.lifecycle.disabled')}</Badge> : null;
}
