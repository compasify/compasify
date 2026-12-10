import { Head, Link, useForm } from '@inertiajs/react';
import { Building2 } from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import type { OrgRole } from '@/types/auth';
import type { Organization } from '@/types/org';

export default function AcceptInvite({
    token,
    organization,
    role,
    error,
}: {
    token: string;
    organization: Organization;
    role: OrgRole;
    error: string | null;
}) {
    const { t } = useTranslation();
    const form = useForm({});

    const accept = (e: React.FormEvent) => {
        e.preventDefault();
        form.post(`/invitations/${token}/accept`);
    };

    return (
        <AppShell>
            <Head title={t('orgs.acceptInviteTitle')} />
            <div className="mx-auto max-w-md py-12">
                <Card>
                    <CardHeader className="text-center items-center">
                        <div className="mb-2 flex h-12 w-12 items-center justify-center rounded-xl bg-[var(--accent-subtle)] text-[var(--accent-fg)]">
                            <Building2 className="h-6 w-6" />
                        </div>
                        <CardTitle>{t('orgs.acceptInviteTitle')}</CardTitle>
                        <CardDescription>
                            {t('orgs.acceptInviteDescription', { org: organization.name, role })}
                        </CardDescription>
                    </CardHeader>
                    <CardContent className="space-y-4">
                        <div className="flex items-center justify-center gap-2">
                            <Badge variant="primary">{organization.name}</Badge>
                            <Badge variant="outline">{role}</Badge>
                        </div>

                        {error ? (
                            <div className="rounded-md bg-[var(--danger-bg)] p-3 text-center text-xs text-[var(--danger-fg)]">
                                {error}
                            </div>
                        ) : (
                            <form onSubmit={accept}>
                                <Button type="submit" className="w-full" disabled={form.processing}>
                                    {t('orgs.acceptInviteButton')}
                                </Button>
                            </form>
                        )}

                        <div className="text-center">
                            <Link href="/your-work" className="text-xs text-[var(--text-muted)] hover:underline">
                                {t('common.back')}
                            </Link>
                        </div>
                    </CardContent>
                </Card>
            </div>
        </AppShell>
    );
}
