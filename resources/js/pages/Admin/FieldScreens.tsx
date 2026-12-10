import { Head, router, usePage } from '@inertiajs/react';
import { Columns3, Plus, Trash2 } from 'lucide-react';
import { useState } from 'react';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { AppShell } from '@/layouts/AppShell';
import { useTranslation } from '@/i18n';
import type { SharedPageProps } from '@/types/auth';
import type { CustomFieldDto, FieldScreenDto, FieldScreenSchemeDto, ScreenFieldEntryDto } from '@/types/m3';
import type { Organization } from '@/types/org';

interface FieldScreensPageProps extends SharedPageProps {
    organization: Organization;
    screens: FieldScreenDto[];
    screenSchemes: FieldScreenSchemeDto[];
    customFields: CustomFieldDto[];
    canManage: boolean;
}

const SYSTEM_FIELDS = [
    'summary',
    'description',
    'priority_id',
    'assignee_id',
    'story_points',
    'labels',
    'due_date',
    'resolution_id',
    'security_level_id',
];

export default function AdminFieldScreens() {
    const { t } = useTranslation();
    const { screens, screenSchemes, customFields, canManage } = usePage<FieldScreensPageProps>().props;

    // Screen modal
    const [screenOpen, setScreenOpen] = useState(false);
    const [editingScreen, setEditingScreen] = useState<FieldScreenDto | null>(null);
    const [screenName, setScreenName] = useState('');
    const [screenDesc, setScreenDesc] = useState('');
    const [screenEntries, setScreenEntries] = useState<ScreenFieldEntryDto[]>([]);

    // Scheme modal
    const [schemeOpen, setSchemeOpen] = useState(false);
    const [editingScheme, setEditingScheme] = useState<FieldScreenSchemeDto | null>(null);
    const [schemeName, setSchemeName] = useState('');
    const [createScreenId, setCreateScreenId] = useState('');
    const [editScreenId, setEditScreenId] = useState('');
    const [viewScreenId, setViewScreenId] = useState('');

    const openCreateScreen = () => {
        setEditingScreen(null);
        setScreenName('');
        setScreenDesc('');
        setScreenEntries([
            { field: 'summary', required: true },
            { field: 'priority_id', required: false },
        ]);
        setScreenOpen(true);
    };

    const openEditScreen = (s: FieldScreenDto) => {
        setEditingScreen(s);
        setScreenName(s.name);
        setScreenDesc(s.description ?? '');
        setScreenEntries(Array.isArray(s.fields_config) ? s.fields_config : []);
        setScreenOpen(true);
    };

    const toggleFieldInScreen = (fieldKey: string, cfId?: number) => {
        setScreenEntries((prev) => {
            const exists = prev.some((e) => e.field === fieldKey);
            if (exists) return prev.filter((e) => e.field !== fieldKey);
            return [...prev, { field: fieldKey, custom_field_id: cfId ?? null, required: false }];
        });
    };

    const toggleFieldRequired = (fieldKey: string) => {
        setScreenEntries((prev) => prev.map((e) => (e.field === fieldKey ? { ...e, required: !e.required } : e)));
    };

    const saveScreen = () => {
        if (!screenName.trim()) return;
        const payload = {
            kind: 'screen',
            name: screenName.trim(),
            description: screenDesc.trim() || null,
            fields_config: screenEntries as never,
        };
        if (editingScreen) {
            router.patch(`/admin/field-screens/${editingScreen.id}`, payload, {
                onSuccess: () => setScreenOpen(false),
            });
        } else {
            router.post('/admin/field-screens', payload, {
                onSuccess: () => setScreenOpen(false),
            });
        }
    };

    const openCreateScheme = () => {
        setEditingScheme(null);
        setSchemeName('');
        setCreateScreenId('');
        setEditScreenId('');
        setViewScreenId('');
        setSchemeOpen(true);
    };

    const openEditScheme = (sc: FieldScreenSchemeDto) => {
        setEditingScheme(sc);
        setSchemeName(sc.name);
        setCreateScreenId(sc.create_screen_id ? String(sc.create_screen_id) : '');
        setEditScreenId(sc.edit_screen_id ? String(sc.edit_screen_id) : '');
        setViewScreenId(sc.view_screen_id ? String(sc.view_screen_id) : '');
        setSchemeOpen(true);
    };

    const saveScheme = () => {
        if (!schemeName.trim()) return;
        const payload = {
            kind: 'scheme',
            name: schemeName.trim(),
            create_screen_id: createScreenId ? Number(createScreenId) : null,
            edit_screen_id: editScreenId ? Number(editScreenId) : null,
            view_screen_id: viewScreenId ? Number(viewScreenId) : null,
        };
        if (editingScheme) {
            router.patch(`/admin/field-screens/${editingScheme.id}`, payload, {
                onSuccess: () => setSchemeOpen(false),
            });
        } else {
            router.post('/admin/field-screens', payload, {
                onSuccess: () => setSchemeOpen(false),
            });
        }
    };

    return (
        <AppShell>
            <Head title={t('m3.admin.fieldScreensTitle')} />

            <div className="mx-auto max-w-5xl space-y-6 px-4 py-6 sm:px-6">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div>
                        <h1 className="text-xl font-semibold text-[var(--text-primary)]">
                            {t('m3.admin.fieldScreensTitle')}
                        </h1>
                        <p className="text-xs text-[var(--text-muted)]">{t('m3.admin.fieldScreensSubtitle')}</p>
                    </div>
                    {canManage && (
                        <div className="flex gap-2">
                            <Button size="sm" variant="outline" onClick={openCreateScheme} className="gap-1.5 text-xs">
                                <Plus className="h-3.5 w-3.5" />
                                {t('m3.admin.newScheme')}
                            </Button>
                            <Button size="sm" onClick={openCreateScreen} className="gap-1.5 text-xs">
                                <Plus className="h-3.5 w-3.5" />
                                {t('m3.admin.newScreen')}
                            </Button>
                        </div>
                    )}
                </div>

                {/* Screens list */}
                <section className="space-y-2">
                    <h2 className="text-sm font-semibold text-[var(--text-primary)]">{t('nav.fieldScreens')}</h2>
                    <div className="divide-y divide-[var(--border-subtle)] rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] shadow-xs">
                        {screens.length === 0 ? (
                            <p className="p-8 text-center text-xs text-[var(--text-muted)]">{t('m5Extra.noScreens')}</p>
                        ) : (
                            screens.map((s) => (
                                <div key={s.id} className="flex items-center justify-between gap-3 px-4 py-3">
                                    <div>
                                        <div className="flex items-center gap-2 text-sm font-semibold">
                                            <Columns3 className="h-4 w-4 text-[var(--accent-fg)]" />
                                            <span>{s.name}</span>
                                        </div>
                                        <p className="mt-0.5 text-xs text-[var(--text-muted)]">
                                            {(s.fields_config ?? []).map((f) => f.field).join(', ') ||
                                                t('m5Extra.noFields')}
                                        </p>
                                    </div>
                                    {canManage && (
                                        <div className="flex items-center gap-1.5">
                                            <Button
                                                size="sm"
                                                variant="outline"
                                                onClick={() => openEditScreen(s)}
                                                className="h-7 text-xs"
                                            >
                                                {t('common.edit')}
                                            </Button>
                                            <Button
                                                size="sm"
                                                variant="ghost"
                                                aria-label={t('common.delete')}
                                                title={t('common.delete')}
                                                className="h-7 w-7 p-0 text-rose-500"
                                                onClick={() =>
                                                    router.delete(`/admin/field-screens/${s.id}?kind=screen`, {
                                                        preserveScroll: true,
                                                    })
                                                }
                                            >
                                                <Trash2 className="h-3.5 w-3.5" />
                                            </Button>
                                        </div>
                                    )}
                                </div>
                            ))
                        )}
                    </div>
                </section>

                {/* Screen Schemes list */}
                <section className="space-y-2">
                    <h2 className="text-sm font-semibold text-[var(--text-primary)]">
                        {t('m5Extra.fieldScreenSchemes')}
                    </h2>
                    <div className="divide-y divide-[var(--border-subtle)] rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] shadow-xs">
                        {screenSchemes.length === 0 ? (
                            <p className="p-8 text-center text-xs text-[var(--text-muted)]">
                                {t('m5Extra.noScreenSchemes')}
                            </p>
                        ) : (
                            screenSchemes.map((sc) => (
                                <div key={sc.id} className="flex items-center justify-between gap-3 px-4 py-3">
                                    <div>
                                        <div className="text-sm font-semibold">{sc.name}</div>
                                        <p className="text-xs text-[var(--text-muted)]">
                                            {t('m5Extra.screenCreatePrefix')}{' '}
                                            {screens.find((s) => s.id === sc.create_screen_id)?.name ??
                                                t('m5Extra.defaultLabel')}{' '}
                                            · {t('m5Extra.screenEditPrefix')}{' '}
                                            {screens.find((s) => s.id === sc.edit_screen_id)?.name ??
                                                t('m5Extra.defaultLabel')}{' '}
                                            · {t('m5Extra.screenViewPrefix')}{' '}
                                            {screens.find((s) => s.id === sc.view_screen_id)?.name ??
                                                t('m5Extra.defaultLabel')}
                                        </p>
                                    </div>
                                    {canManage && (
                                        <div className="flex items-center gap-1.5">
                                            <Button
                                                size="sm"
                                                variant="outline"
                                                onClick={() => openEditScheme(sc)}
                                                className="h-7 text-xs"
                                            >
                                                {t('common.edit')}
                                            </Button>
                                            <Button
                                                size="sm"
                                                variant="ghost"
                                                aria-label={t('common.delete')}
                                                title={t('common.delete')}
                                                className="h-7 w-7 p-0 text-rose-500"
                                                onClick={() =>
                                                    router.delete(`/admin/field-screens/${sc.id}?kind=scheme`, {
                                                        preserveScroll: true,
                                                    })
                                                }
                                            >
                                                <Trash2 className="h-3.5 w-3.5" />
                                            </Button>
                                        </div>
                                    )}
                                </div>
                            ))
                        )}
                    </div>
                </section>
            </div>

            {/* Screen Dialog */}
            <Dialog open={screenOpen} onOpenChange={setScreenOpen}>
                <DialogContent className="max-w-lg">
                    <DialogHeader>
                        <DialogTitle>
                            {editingScreen ? `${t('common.edit')}: ${editingScreen.name}` : t('m3.admin.newScreen')}
                        </DialogTitle>
                    </DialogHeader>
                    <div className="space-y-3 text-xs">
                        <div>
                            <label className="mb-1 block font-medium">{t('common.name')}</label>
                            <Input value={screenName} onChange={(e) => setScreenName(e.target.value)} />
                        </div>
                        <div>
                            <label className="mb-1 block font-medium">{t('common.description')}</label>
                            <Input value={screenDesc} onChange={(e) => setScreenDesc(e.target.value)} />
                        </div>
                        <div className="space-y-2 rounded-lg bg-[var(--bg-subtle)] p-3">
                            <div className="font-semibold">{t('m5Extra.fieldsOnScreen')}</div>
                            {[
                                ...SYSTEM_FIELDS.map((f) => ({
                                    key: f,
                                    label: f,
                                    cfId: undefined as number | undefined,
                                })),
                                ...customFields.map((cf) => ({
                                    key: `cf_${cf.id}`,
                                    label: `${cf.name} (cf_${cf.id})`,
                                    cfId: cf.id,
                                })),
                            ].map((item) => {
                                const entry = screenEntries.find((e) => e.field === item.key);
                                return (
                                    <div key={item.key} className="flex items-center justify-between">
                                        <label className="inline-flex items-center gap-2">
                                            <input
                                                type="checkbox"
                                                checked={Boolean(entry)}
                                                onChange={() => toggleFieldInScreen(item.key, item.cfId)}
                                            />
                                            <span>{item.label}</span>
                                        </label>
                                        {entry && (
                                            <label className="inline-flex items-center gap-1 text-[11px] text-[var(--text-muted)]">
                                                <input
                                                    type="checkbox"
                                                    checked={entry.required}
                                                    onChange={() => toggleFieldRequired(item.key)}
                                                />
                                                <span>{t('m3.admin.required')}</span>
                                            </label>
                                        )}
                                    </div>
                                );
                            })}
                        </div>
                        <div className="flex justify-end gap-2 pt-2">
                            <Button variant="outline" size="sm" onClick={() => setScreenOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button size="sm" onClick={saveScreen}>
                                {t('common.save')}
                            </Button>
                        </div>
                    </div>
                </DialogContent>
            </Dialog>

            {/* Scheme Dialog */}
            <Dialog open={schemeOpen} onOpenChange={setSchemeOpen}>
                <DialogContent>
                    <DialogHeader>
                        <DialogTitle>
                            {editingScheme ? `Edit: ${editingScheme.name}` : t('m3.admin.newScheme')}
                        </DialogTitle>
                    </DialogHeader>
                    <div className="space-y-3 text-xs">
                        <div>
                            <label className="mb-1 block font-medium">{t('common.name')}</label>
                            <Input value={schemeName} onChange={(e) => setSchemeName(e.target.value)} />
                        </div>
                        {[
                            [t('m3.admin.createScreen'), createScreenId, setCreateScreenId] as const,
                            [t('m3.admin.editScreen'), editScreenId, setEditScreenId] as const,
                            [t('m3.admin.viewScreen'), viewScreenId, setViewScreenId] as const,
                        ].map(([label, val, setter]) => (
                            <div key={label}>
                                <label className="mb-1 block font-medium">{label}</label>
                                <Select
                                    value={val || '__default__'}
                                    onValueChange={(next) => setter(next === '__default__' ? '' : next)}
                                >
                                    <SelectTrigger className="h-9 text-xs">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="__default__">{t('common.none')}</SelectItem>
                                        {screens.map((s) => (
                                            <SelectItem key={s.id} value={String(s.id)}>
                                                {s.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>
                        ))}
                        <div className="flex justify-end gap-2 pt-2">
                            <Button variant="outline" size="sm" onClick={() => setSchemeOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button size="sm" onClick={saveScheme}>
                                {t('common.save')}
                            </Button>
                        </div>
                    </div>
                </DialogContent>
            </Dialog>
        </AppShell>
    );
}
