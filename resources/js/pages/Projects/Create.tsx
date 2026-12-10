import { Head, Link, useForm } from '@inertiajs/react';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import type { UserSummary } from '@/types/auth';
import type { NotificationSchemeDto, Organization, PermissionSchemeDto, ProjectCategory } from '@/types/org';

const COLORS = ['#0C66E4', '#1F845A', '#6554C0', '#E56910', '#C9372C', '#008DA6'];

export default function ProjectsCreate({
    organization,
    schemes,
    categories = [],
    notificationSchemes = [],
    users,
}: {
    organization: Organization;
    schemes: PermissionSchemeDto[];
    categories?: ProjectCategory[];
    notificationSchemes?: NotificationSchemeDto[];
    users: UserSummary[];
}) {
    const { t } = useTranslation();
    const defaultScheme = schemes.find((s) => s.is_default) ?? schemes[0];
    const defaultNotifScheme = notificationSchemes.find((s) => s.is_default) ?? notificationSchemes[0];

    const form = useForm({
        name: '',
        key: '',
        description: '',
        template: 'scrum',
        lead_id: users[0]?.id ? String(users[0].id) : '',
        default_assignee: 'unassigned',
        avatar_color: COLORS[0],
        permission_scheme_id: defaultScheme ? String(defaultScheme.id) : '',
        category_id: 'none',
        notification_scheme_id: defaultNotifScheme ? String(defaultNotifScheme.id) : 'none',
    });

    const submit = (e: React.FormEvent) => {
        e.preventDefault();
        form.transform((data) => ({
            ...data,
            lead_id: data.lead_id ? Number(data.lead_id) : null,
            permission_scheme_id: data.permission_scheme_id ? Number(data.permission_scheme_id) : null,
            category_id: data.category_id !== 'none' ? Number(data.category_id) : null,
            notification_scheme_id: data.notification_scheme_id !== 'none' ? Number(data.notification_scheme_id) : null,
        }));
        form.post('/projects');
    };

    return (
        <AppShell>
            <Head title={t('projects.createProject')} />
            <div className="mx-auto max-w-2xl space-y-6">
                <div>
                    <h1 className="text-2xl font-bold tracking-tight">{t('projects.createProject')}</h1>
                    <p className="text-sm text-[var(--text-muted)]">{organization.name}</p>
                </div>

                <Card>
                    <CardHeader>
                        <CardTitle>{t('projects.createProject')}</CardTitle>
                        <CardDescription>{t('projects.keyHint')}</CardDescription>
                    </CardHeader>
                    <CardContent>
                        <form onSubmit={submit} className="space-y-4">
                            <div className="grid gap-4 sm:grid-cols-2">
                                <div className="space-y-1">
                                    <Label htmlFor="proj-name">{t('projects.nameLabel')}</Label>
                                    <Input
                                        id="proj-name"
                                        value={form.data.name}
                                        onChange={(e) => {
                                            const name = e.target.value;
                                            form.setData((prev) => ({
                                                ...prev,
                                                name,
                                                key:
                                                    prev.key ||
                                                    name
                                                        .replace(/[^A-Za-z0-9]/g, '')
                                                        .slice(0, 4)
                                                        .toUpperCase(),
                                            }));
                                        }}
                                        required
                                    />
                                    {form.errors.name && (
                                        <p className="text-xs text-[var(--danger-fg)]">{form.errors.name}</p>
                                    )}
                                </div>

                                <div className="space-y-1">
                                    <Label htmlFor="proj-key">{t('projects.keyLabel')}</Label>
                                    <Input
                                        id="proj-key"
                                        value={form.data.key}
                                        onChange={(e) => form.setData('key', e.target.value.toUpperCase())}
                                        maxLength={10}
                                        required
                                    />
                                    {form.errors.key && (
                                        <p className="text-xs text-[var(--danger-fg)]">{form.errors.key}</p>
                                    )}
                                </div>
                            </div>

                            <div className="space-y-1.5">
                                <Label>{t('projects.templateLabel')}</Label>
                                <div className="grid gap-3 sm:grid-cols-2">
                                    {(['scrum', 'kanban'] as const).map((tpl) => (
                                        <button
                                            key={tpl}
                                            type="button"
                                            onClick={() => form.setData('template', tpl)}
                                            className={`rounded-lg border p-3.5 text-left transition-colors cursor-pointer ${
                                                form.data.template === tpl
                                                    ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)]'
                                                    : 'border-[var(--border-default)] hover:bg-[var(--bg-surface)]'
                                            }`}
                                        >
                                            <p className="text-sm font-semibold">
                                                {tpl === 'scrum' ? t('projects.scrum') : t('projects.kanban')}
                                            </p>
                                            <p className="mt-1 text-xs text-[var(--text-muted)]">
                                                {tpl === 'scrum' ? t('projects.scrumDesc') : t('projects.kanbanDesc')}
                                            </p>
                                        </button>
                                    ))}
                                </div>
                            </div>

                            <div className="grid gap-4 sm:grid-cols-2">
                                <div className="space-y-1">
                                    <Label>{t('projects.leadLabel')}</Label>
                                    <Select
                                        value={form.data.lead_id}
                                        onValueChange={(val) => form.setData('lead_id', val)}
                                    >
                                        <SelectTrigger>
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            {users.map((u) => (
                                                <SelectItem key={u.id} value={String(u.id)}>
                                                    {u.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>

                                <div className="space-y-1">
                                    <Label>{t('projects.permissionSchemeLabel')}</Label>
                                    <Select
                                        value={form.data.permission_scheme_id}
                                        onValueChange={(val) => form.setData('permission_scheme_id', val)}
                                    >
                                        <SelectTrigger>
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            {schemes.map((s) => (
                                                <SelectItem key={s.id} value={String(s.id)}>
                                                    {s.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>
                            </div>

                            <div className="grid gap-4 sm:grid-cols-2">
                                <div className="space-y-1">
                                    <Label>{t('projects.categoryLabel')}</Label>
                                    <Select
                                        value={form.data.category_id}
                                        onValueChange={(val) => form.setData('category_id', val)}
                                    >
                                        <SelectTrigger>
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="none">{t('projects.noCategory')}</SelectItem>
                                            {categories.map((c) => (
                                                <SelectItem key={c.id} value={String(c.id)}>
                                                    {c.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>

                                <div className="space-y-1">
                                    <Label>{t('projects.notificationSchemeLabel')}</Label>
                                    <Select
                                        value={form.data.notification_scheme_id}
                                        onValueChange={(val) => form.setData('notification_scheme_id', val)}
                                    >
                                        <SelectTrigger>
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="none">{t('common.none')}</SelectItem>
                                            {notificationSchemes.map((ns) => (
                                                <SelectItem key={ns.id} value={String(ns.id)}>
                                                    {ns.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>
                            </div>

                            <div className="space-y-1">
                                <Label htmlFor="proj-desc">{t('projects.descriptionLabel')}</Label>
                                <Textarea
                                    id="proj-desc"
                                    value={form.data.description}
                                    onChange={(e) => form.setData('description', e.target.value)}
                                    rows={3}
                                />
                            </div>

                            <div className="space-y-1.5">
                                <Label>{t('projects.avatarColorLabel')}</Label>
                                <div className="flex gap-2">
                                    {COLORS.map((color) => (
                                        <button
                                            key={color}
                                            type="button"
                                            onClick={() => form.setData('avatar_color', color)}
                                            className={`h-7 w-7 rounded-md cursor-pointer ${
                                                form.data.avatar_color === color
                                                    ? 'ring-2 ring-offset-2 ring-[var(--accent-primary)]'
                                                    : ''
                                            }`}
                                            style={{ backgroundColor: color }}
                                        />
                                    ))}
                                </div>
                            </div>

                            <div className="flex justify-end gap-2 pt-2">
                                <Button asChild variant="ghost">
                                    <Link href="/projects">{t('common.cancel')}</Link>
                                </Button>
                                <Button type="submit" disabled={form.processing}>
                                    {form.processing ? t('common.creating') : t('projects.createProject')}
                                </Button>
                            </div>
                        </form>
                    </CardContent>
                </Card>
            </div>
        </AppShell>
    );
}
