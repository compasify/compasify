import { Head, useForm } from '@inertiajs/react';
import { Building2, Plus } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import type { Organization } from '@/types/org';

export default function OrganizationSettings({
    organization,
    canManage,
}: {
    organization: Organization;
    canManage: boolean;
}) {
    const { t } = useTranslation();

    const updateForm = useForm({
        name: organization.name,
        slug: organization.slug,
    });

    const createForm = useForm({
        name: '',
        slug: '',
    });

    const submitUpdate = (e: React.FormEvent) => {
        e.preventDefault();
        updateForm.patch('/organizations/settings');
    };

    const submitCreate = (e: React.FormEvent) => {
        e.preventDefault();
        createForm.post('/organizations', {
            onSuccess: () => createForm.reset(),
        });
    };

    return (
        <AppShell>
            <Head title={t('orgs.settingsTitle')} />
            <div className="space-y-6">
                <div>
                    <h1 className="text-2xl font-bold tracking-tight">{t('orgs.settingsTitle')}</h1>
                    <p className="text-sm text-[var(--text-muted)]">{t('orgs.settingsSubtitle')}</p>
                </div>

                <div className="grid gap-6 lg:grid-cols-2">
                    <Card>
                        <CardHeader>
                            <CardTitle className="flex items-center gap-2">
                                <Building2 className="h-4 w-4 text-[var(--accent-fg)]" />
                                <span>{organization.name}</span>
                            </CardTitle>
                            <CardDescription>/{organization.slug}</CardDescription>
                        </CardHeader>
                        <CardContent>
                            <form onSubmit={submitUpdate} className="space-y-4">
                                <div className="space-y-1">
                                    <Label htmlFor="org-name">{t('orgs.orgNameLabel')}</Label>
                                    <Input
                                        id="org-name"
                                        disabled={!canManage}
                                        value={updateForm.data.name}
                                        onChange={(e) => updateForm.setData('name', e.target.value)}
                                        required
                                    />
                                    {updateForm.errors.name && (
                                        <p className="text-xs text-[var(--danger-fg)]">{updateForm.errors.name}</p>
                                    )}
                                </div>
                                <div className="space-y-1">
                                    <Label htmlFor="org-slug">{t('orgs.orgSlugLabel')}</Label>
                                    <Input
                                        id="org-slug"
                                        disabled={!canManage}
                                        value={updateForm.data.slug}
                                        onChange={(e) => updateForm.setData('slug', e.target.value)}
                                        required
                                    />
                                    {updateForm.errors.slug && (
                                        <p className="text-xs text-[var(--danger-fg)]">{updateForm.errors.slug}</p>
                                    )}
                                </div>
                                {canManage && (
                                    <Button type="submit" disabled={updateForm.processing}>
                                        {updateForm.processing ? t('common.saving') : t('common.save')}
                                    </Button>
                                )}
                            </form>
                        </CardContent>
                    </Card>

                    <Card>
                        <CardHeader>
                            <CardTitle className="flex items-center gap-2">
                                <Plus className="h-4 w-4 text-[var(--accent-fg)]" />
                                <span>{t('orgs.createOrgTitle')}</span>
                            </CardTitle>
                        </CardHeader>
                        <CardContent>
                            <form onSubmit={submitCreate} className="space-y-4">
                                <div className="space-y-1">
                                    <Label htmlFor="new-org-name">{t('orgs.orgNameLabel')}</Label>
                                    <Input
                                        id="new-org-name"
                                        value={createForm.data.name}
                                        onChange={(e) => createForm.setData('name', e.target.value)}
                                        placeholder="Orion Labs"
                                        required
                                    />
                                    {createForm.errors.name && (
                                        <p className="text-xs text-[var(--danger-fg)]">{createForm.errors.name}</p>
                                    )}
                                </div>
                                <div className="space-y-1">
                                    <Label htmlFor="new-org-slug">{t('orgs.orgSlugLabel')}</Label>
                                    <Input
                                        id="new-org-slug"
                                        value={createForm.data.slug}
                                        onChange={(e) => createForm.setData('slug', e.target.value)}
                                        placeholder="orion-labs"
                                    />
                                    {createForm.errors.slug && (
                                        <p className="text-xs text-[var(--danger-fg)]">{createForm.errors.slug}</p>
                                    )}
                                </div>
                                <Button type="submit" variant="outline" disabled={createForm.processing}>
                                    {t('nav.createOrg')}
                                </Button>
                            </form>
                        </CardContent>
                    </Card>
                </div>
            </div>
        </AppShell>
    );
}
