import { Head, router, usePage } from '@inertiajs/react';
import { Columns3, Layers, Plus, Trash2 } from 'lucide-react';
import { useState } from 'react';
import { ConfirmDialog } from '@/components/approvals/ConfirmDialog';
import {
    SettingsCard,
    SettingsEmpty,
    SettingsField,
    SettingsPageHeader,
    SettingsRow,
    SettingsRows,
} from '@/components/settings/SettingsPrimitives';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { OrgAdminLayout } from '@/layouts/OrgAdminLayout';
import { type TranslationKey, useTranslation } from '@/i18n';
import type { SharedPageProps } from '@/types/auth';
import type { CustomFieldDto, FieldScreenDto, FieldScreenSchemeDto, ScreenFieldEntryDto } from '@/types/search';
import type { Organization } from '@/types/org';

interface FieldScreensPageProps extends SharedPageProps {
    organization: Organization;
    screens: FieldScreenDto[];
    screenSchemes: FieldScreenSchemeDto[];
    customFields: CustomFieldDto[];
    canManage: boolean;
}

const SYSTEM_FIELDS: Record<string, TranslationKey> = {
    summary: 'search.admin.fieldSummary',
    description: 'common.description',
    priority_id: 'issues.priority',
    assignee_id: 'issues.assignee',
    story_points: 'issues.storyPoints',
    labels: 'issues.labels',
    due_date: 'issues.dueDate',
    resolution_id: 'issues.resolution',
    security_level_id: 'search.admin.securityLevel',
};

export default function AdminFieldScreens() {
    const { t } = useTranslation();
    const { screens, screenSchemes, customFields, canManage } = usePage<FieldScreensPageProps>().props;

    const [deleteTarget, setDeleteTarget] = useState<{
        id: number;
        name: string;
        kind: 'screen' | 'scheme';
    } | null>(null);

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

    const confirmDelete = () => {
        if (!deleteTarget) return;
        router.delete(`/admin/field-screens/${deleteTarget.id}?kind=${deleteTarget.kind}`, { preserveScroll: true });
        setDeleteTarget(null);
    };

    const fieldLabel = (key: string) => {
        const systemKey = SYSTEM_FIELDS[key];
        if (systemKey) return t(systemKey);
        return customFields.find((cf) => `cf_${cf.id}` === key)?.name ?? key;
    };

    const screenLabel = (id: number | null | undefined) =>
        screens.find((s) => s.id === id)?.name ?? t('ui.defaultLabel');

    const rowActions = (name: string, onEdit: () => void, onDelete: () => void) =>
        canManage && (
            <>
                <Button
                    type="button"
                    size="sm"
                    variant="outline"
                    aria-label={`${t('common.edit')}: ${name}`}
                    onClick={onEdit}
                >
                    {t('common.edit')}
                </Button>
                <Button
                    type="button"
                    size="icon"
                    variant="ghost"
                    aria-label={`${t('common.delete')}: ${name}`}
                    title={t('common.delete')}
                    className="text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                    onClick={onDelete}
                >
                    <Trash2 className="h-4 w-4" />
                </Button>
            </>
        );

    const availableFields: { key: string; customFieldId?: number }[] = [
        ...Object.keys(SYSTEM_FIELDS).map((key) => ({ key })),
        ...customFields.map((cf) => ({ key: `cf_${cf.id}`, customFieldId: cf.id })),
    ];

    return (
        <OrgAdminLayout>
            <Head title={t('search.admin.fieldScreensTitle')} />
            <SettingsPageHeader
                icon={Columns3}
                title={t('search.admin.fieldScreensTitle')}
                subtitle={t('search.admin.fieldScreensSubtitle')}
            />

            <div className="space-y-6">
                <SettingsCard
                    title={t('nav.fieldScreens')}
                    count={screens.length}
                    action={
                        canManage && (
                            <Button type="button" size="sm" onClick={openCreateScreen}>
                                <Plus className="h-4 w-4" />
                                {t('search.admin.newScreen')}
                            </Button>
                        )
                    }
                >
                    {screens.length === 0 ? (
                        <SettingsEmpty>{t('ui.noScreens')}</SettingsEmpty>
                    ) : (
                        <SettingsRows>
                            {screens.map((s) => (
                                <SettingsRow
                                    key={s.id}
                                    icon={Columns3}
                                    title={s.name}
                                    description={
                                        (s.fields_config ?? []).map((f) => fieldLabel(f.field)).join(', ') ||
                                        t('ui.noFields')
                                    }
                                    actions={rowActions(
                                        s.name,
                                        () => openEditScreen(s),
                                        () => setDeleteTarget({ id: s.id, name: s.name, kind: 'screen' }),
                                    )}
                                />
                            ))}
                        </SettingsRows>
                    )}
                </SettingsCard>

                <SettingsCard
                    title={t('ui.fieldScreenSchemes')}
                    count={screenSchemes.length}
                    action={
                        canManage && (
                            <Button type="button" size="sm" variant="outline" onClick={openCreateScheme}>
                                <Plus className="h-4 w-4" />
                                {t('search.admin.newScheme')}
                            </Button>
                        )
                    }
                >
                    {screenSchemes.length === 0 ? (
                        <SettingsEmpty>{t('ui.noScreenSchemes')}</SettingsEmpty>
                    ) : (
                        <SettingsRows>
                            {screenSchemes.map((sc) => (
                                <SettingsRow
                                    key={sc.id}
                                    icon={Layers}
                                    title={sc.name}
                                    description={[
                                        `${t('ui.screenCreatePrefix')} ${screenLabel(sc.create_screen_id)}`,
                                        `${t('ui.screenEditPrefix')} ${screenLabel(sc.edit_screen_id)}`,
                                        `${t('ui.screenViewPrefix')} ${screenLabel(sc.view_screen_id)}`,
                                    ].join(' · ')}
                                    actions={rowActions(
                                        sc.name,
                                        () => openEditScheme(sc),
                                        () => setDeleteTarget({ id: sc.id, name: sc.name, kind: 'scheme' }),
                                    )}
                                />
                            ))}
                        </SettingsRows>
                    )}
                </SettingsCard>
            </div>

            <Dialog open={screenOpen} onOpenChange={setScreenOpen}>
                <DialogContent
                    header={
                        <DialogHeader>
                            <DialogTitle>
                                {editingScreen
                                    ? `${t('common.edit')}: ${editingScreen.name}`
                                    : t('search.admin.newScreen')}
                            </DialogTitle>
                        </DialogHeader>
                    }
                >
                    <div className="space-y-4">
                        <SettingsField id="screen-name" label={t('common.name')}>
                            <Input
                                id="screen-name"
                                value={screenName}
                                onChange={(e) => setScreenName(e.target.value)}
                            />
                        </SettingsField>
                        <SettingsField id="screen-description" label={t('common.description')}>
                            <Input
                                id="screen-description"
                                value={screenDesc}
                                onChange={(e) => setScreenDesc(e.target.value)}
                            />
                        </SettingsField>
                        <div role="group" aria-label={t('ui.fieldsOnScreen')}>
                            <p className="pb-2 text-xs font-semibold text-[var(--text-secondary)]">
                                {t('ui.fieldsOnScreen')}
                            </p>
                            <ul className="divide-y divide-[var(--border-subtle)] border-y border-[var(--border-subtle)]">
                                {availableFields.map((item) => {
                                    const entry = screenEntries.find((e) => e.field === item.key);
                                    const label = fieldLabel(item.key);
                                    return (
                                        <li key={item.key} className="flex items-center justify-between gap-3">
                                            <label className="flex min-w-0 flex-1 cursor-pointer items-center gap-2 py-2 text-sm">
                                                <Checkbox
                                                    checked={Boolean(entry)}
                                                    onCheckedChange={() =>
                                                        toggleFieldInScreen(item.key, item.customFieldId)
                                                    }
                                                />
                                                <span className="min-w-0 wrap-anywhere">{label}</span>
                                                {item.customFieldId !== undefined && (
                                                    <span className="shrink-0 font-mono text-xs text-[var(--text-muted)]">
                                                        {item.key}
                                                    </span>
                                                )}
                                            </label>
                                            {entry && (
                                                <label className="flex shrink-0 cursor-pointer items-center gap-2 py-2 text-xs text-[var(--text-muted)]">
                                                    <Checkbox
                                                        checked={entry.required}
                                                        aria-label={`${t('search.admin.required')}: ${label}`}
                                                        onCheckedChange={() => toggleFieldRequired(item.key)}
                                                    />
                                                    <span>{t('search.admin.required')}</span>
                                                </label>
                                            )}
                                        </li>
                                    );
                                })}
                            </ul>
                        </div>
                        <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                            <Button type="button" variant="outline" onClick={() => setScreenOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="button" onClick={saveScreen}>
                                {t('common.save')}
                            </Button>
                        </div>
                    </div>
                </DialogContent>
            </Dialog>

            <Dialog open={schemeOpen} onOpenChange={setSchemeOpen}>
                <DialogContent
                    header={
                        <DialogHeader>
                            <DialogTitle>
                                {editingScheme
                                    ? `${t('common.edit')}: ${editingScheme.name}`
                                    : t('search.admin.newScheme')}
                            </DialogTitle>
                        </DialogHeader>
                    }
                >
                    <div className="space-y-4">
                        <SettingsField id="screen-scheme-name" label={t('common.name')}>
                            <Input
                                id="screen-scheme-name"
                                value={schemeName}
                                onChange={(e) => setSchemeName(e.target.value)}
                            />
                        </SettingsField>
                        {[
                            {
                                id: 'scheme-create-screen',
                                label: t('search.admin.createScreen'),
                                value: createScreenId,
                                onChange: setCreateScreenId,
                            },
                            {
                                id: 'scheme-edit-screen',
                                label: t('search.admin.editScreen'),
                                value: editScreenId,
                                onChange: setEditScreenId,
                            },
                            {
                                id: 'scheme-view-screen',
                                label: t('search.admin.viewScreen'),
                                value: viewScreenId,
                                onChange: setViewScreenId,
                            },
                        ].map((field) => (
                            <SettingsField key={field.id} id={field.id} label={field.label}>
                                <Select
                                    value={field.value || '__default__'}
                                    onValueChange={(next) => field.onChange(next === '__default__' ? '' : next)}
                                >
                                    <SelectTrigger id={field.id}>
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
                            </SettingsField>
                        ))}
                        <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                            <Button type="button" variant="outline" onClick={() => setSchemeOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="button" onClick={saveScheme}>
                                {t('common.save')}
                            </Button>
                        </div>
                    </div>
                </DialogContent>
            </Dialog>

            <ConfirmDialog
                open={deleteTarget !== null}
                onOpenChange={(open) => !open && setDeleteTarget(null)}
                title={deleteTarget ? `${t('common.delete')}: ${deleteTarget.name}` : ''}
                description={t('common.confirmDeleteDesc')}
                confirmLabel={t('common.delete')}
                cancelLabel={t('common.cancel')}
                destructive
                onConfirm={confirmDelete}
            />
        </OrgAdminLayout>
    );
}
