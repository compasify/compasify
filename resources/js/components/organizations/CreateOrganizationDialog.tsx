import { useForm } from '@inertiajs/react';
import { SettingsField } from '@/components/settings/SettingsPrimitives';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { useTranslation } from '@/i18n';

export function CreateOrganizationDialog({
    open,
    onOpenChange,
}: {
    open: boolean;
    onOpenChange: (open: boolean) => void;
}) {
    const { t } = useTranslation();
    const form = useForm({
        name: '',
        slug: '',
    });

    const submit = (e: React.FormEvent) => {
        e.preventDefault();
        form.post('/organizations', {
            onSuccess: () => {
                form.reset();
                onOpenChange(false);
            },
        });
    };

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent
                header={
                    <DialogHeader>
                        <DialogTitle>{t('orgs.createOrgTitle')}</DialogTitle>
                    </DialogHeader>
                }
            >
                <form onSubmit={submit} className="space-y-4">
                    <SettingsField id="new-org-name" label={t('orgs.orgNameLabel')} error={form.errors.name}>
                        <Input
                            id="new-org-name"
                            value={form.data.name}
                            onChange={(e) => form.setData('name', e.target.value)}
                            placeholder="Orion Labs"
                            required
                        />
                    </SettingsField>
                    <SettingsField id="new-org-slug" label={t('orgs.orgSlugLabel')} error={form.errors.slug}>
                        <Input
                            id="new-org-slug"
                            value={form.data.slug}
                            onChange={(e) => form.setData('slug', e.target.value)}
                            placeholder="orion-labs"
                        />
                    </SettingsField>
                    <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                        <Button type="button" variant="outline" onClick={() => onOpenChange(false)}>
                            {t('common.cancel')}
                        </Button>
                        <Button type="submit" disabled={form.processing}>
                            {t('nav.createOrg')}
                        </Button>
                    </div>
                </form>
            </DialogContent>
        </Dialog>
    );
}
