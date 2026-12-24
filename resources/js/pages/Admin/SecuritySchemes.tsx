import { Head, router, usePage } from '@inertiajs/react';
import { Lock, Plus, Trash2, X } from 'lucide-react';
import { useState } from 'react';
import { ConfirmDialog } from '@/components/approvals/ConfirmDialog';
import { EmptyState } from '@/components/empty/EmptyState';
import {
    SettingsCard,
    SettingsField,
    SettingsPageHeader,
    SettingsRow,
    SettingsRows,
} from '@/components/settings/SettingsPrimitives';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { OrgAdminLayout } from '@/layouts/OrgAdminLayout';
import { type TranslationKey, useTranslation } from '@/i18n';
import type { SharedPageProps, UserSummary } from '@/types/auth';
import type { IssueSecuritySchemeDto, SecurityMemberType } from '@/types/search';
import type { GroupDto, Organization, ProjectRole } from '@/types/org';

interface SecuritySchemesPageProps extends SharedPageProps {
    organization: Organization;
    schemes: IssueSecuritySchemeDto[];
    users: UserSummary[];
    groups: GroupDto[];
    roles: ProjectRole[];
    canManage: boolean;
}

interface DraftLevel {
    id?: number;
    name: string;
    description: string;
    is_default: boolean;
    members: { member_type: SecurityMemberType; member_id: number | null }[];
}

const MEMBER_TYPES: Record<SecurityMemberType, TranslationKey> = {
    reporter: 'issues.reporter',
    assignee: 'issues.assignee',
    project_lead: 'projects.projectLead',
    user: 'projects.subjectUser',
    group: 'projects.subjectGroup',
    project_role: 'notificationSchemes.recipients.project_role',
};

export default function AdminSecuritySchemes() {
    const { t } = useTranslation();
    const { schemes, users, groups, roles, canManage } = usePage<SecuritySchemesPageProps>().props;

    const [open, setOpen] = useState(false);
    const [editing, setEditing] = useState<IssueSecuritySchemeDto | null>(null);
    const [deleteTarget, setDeleteTarget] = useState<IssueSecuritySchemeDto | null>(null);
    const [name, setName] = useState('');
    const [description, setDescription] = useState('');
    const [levels, setLevels] = useState<DraftLevel[]>([]);

    const openCreate = () => {
        setEditing(null);
        setName('');
        setDescription('');
        setLevels([
            {
                name: 'Confidential',
                description: '',
                is_default: false,
                members: [{ member_type: 'reporter', member_id: null }],
            },
        ]);
        setOpen(true);
    };

    const openEdit = (s: IssueSecuritySchemeDto) => {
        setEditing(s);
        setName(s.name);
        setDescription(s.description ?? '');
        setLevels(
            (s.levels ?? []).map((lv) => ({
                id: lv.id,
                name: lv.name,
                description: lv.description ?? '',
                is_default: lv.is_default,
                members: (lv.members ?? []).map((m) => ({
                    member_type: m.member_type,
                    member_id: m.member_id,
                })),
            })),
        );
        setOpen(true);
    };

    const addLevel = () => {
        setLevels((prev) => [...prev, { name: 'Restricted', description: '', is_default: false, members: [] }]);
    };

    const updateLevel = (levelIdx: number, change: (level: DraftLevel) => DraftLevel) => {
        setLevels((prev) => prev.map((lv, idx) => (idx === levelIdx ? change(lv) : lv)));
    };

    const updateMember = (levelIdx: number, memberIdx: number, member: DraftLevel['members'][number]) => {
        updateLevel(levelIdx, (lv) => ({
            ...lv,
            members: lv.members.map((m, idx) => (idx === memberIdx ? member : m)),
        }));
    };

    const subjectsOf = (type: SecurityMemberType): { id: number; name: string }[] | null =>
        type === 'user' ? users : type === 'group' ? groups : type === 'project_role' ? roles : null;

    const memberLabel = (type: SecurityMemberType, id: number | null) => {
        const typeLabel = t(MEMBER_TYPES[type]);
        if (!id) return typeLabel;
        return `${typeLabel}: ${subjectsOf(type)?.find((subject) => subject.id === id)?.name ?? id}`;
    };

    const confirmDelete = () => {
        if (!deleteTarget) return;
        router.delete(`/admin/security-schemes/${deleteTarget.id}`, { preserveScroll: true });
        setDeleteTarget(null);
    };

    const saveScheme = () => {
        if (!name.trim()) return;
        const payload = {
            name: name.trim(),
            description: description.trim() || null,
            levels: levels.map((lv) => ({
                id: lv.id ?? null,
                name: lv.name.trim() || 'Level',
                description: lv.description.trim() || null,
                is_default: lv.is_default,
                members: lv.members,
            })),
        };
        if (editing) {
            router.patch(`/admin/security-schemes/${editing.id}`, payload, {
                onSuccess: () => setOpen(false),
            });
        } else {
            router.post('/admin/security-schemes', payload, {
                onSuccess: () => setOpen(false),
            });
        }
    };

    return (
        <OrgAdminLayout>
            <Head title={t('search.admin.securitySchemesTitle')} />
            <SettingsPageHeader
                icon={Lock}
                title={t('search.admin.securitySchemesTitle')}
                subtitle={t('search.admin.securitySchemesSubtitle')}
                actions={
                    canManage &&
                    schemes.length > 0 && (
                        <Button type="button" size="sm" onClick={openCreate}>
                            <Plus className="h-4 w-4" />
                            {t('search.admin.newSecurityScheme')}
                        </Button>
                    )
                }
            />

            {schemes.length === 0 ? (
                <EmptyState
                    variant="generic"
                    title={t('ui.noSecuritySchemes')}
                    description={t('search.admin.securitySchemesSubtitle')}
                    actionLabel={canManage ? t('search.admin.newSecurityScheme') : undefined}
                    onAction={canManage ? openCreate : undefined}
                />
            ) : (
                <div className="space-y-6">
                    {schemes.map((s) => (
                        <SettingsCard
                            key={s.id}
                            title={s.name}
                            description={s.description}
                            action={
                                canManage && (
                                    <>
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="outline"
                                            aria-label={`${t('common.edit')}: ${s.name}`}
                                            onClick={() => openEdit(s)}
                                        >
                                            {t('common.edit')}
                                        </Button>
                                        <Button
                                            type="button"
                                            size="icon"
                                            variant="ghost"
                                            title={t('common.delete')}
                                            aria-label={`${t('common.delete')}: ${s.name}`}
                                            className="text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                                            onClick={() => setDeleteTarget(s)}
                                        >
                                            <Trash2 className="h-4 w-4" />
                                        </Button>
                                    </>
                                )
                            }
                        >
                            {(s.levels ?? []).length > 0 && (
                                <SettingsRows>
                                    {s.levels.map((lv) => (
                                        <SettingsRow
                                            key={lv.id}
                                            icon={Lock}
                                            title={lv.name}
                                            meta={
                                                lv.is_default && (
                                                    <Badge variant="primary">{t('search.admin.defaultLevel')}</Badge>
                                                )
                                            }
                                            description={
                                                (lv.members ?? [])
                                                    .map((m) => memberLabel(m.member_type, m.member_id))
                                                    .join(', ') || t('ui.noMembers')
                                            }
                                        />
                                    ))}
                                </SettingsRows>
                            )}
                        </SettingsCard>
                    ))}
                </div>
            )}

            <Dialog open={open} onOpenChange={setOpen}>
                <DialogContent
                    className="max-h-[85dvh] max-w-2xl"
                    header={
                        <DialogHeader>
                            <DialogTitle>
                                {editing ? `${t('common.edit')}: ${editing.name}` : t('search.admin.newSecurityScheme')}
                            </DialogTitle>
                        </DialogHeader>
                    }
                >
                    <div className="space-y-4">
                        <div className="grid gap-4 sm:grid-cols-2">
                            <SettingsField id="security-scheme-name" label={t('common.name')}>
                                <Input
                                    id="security-scheme-name"
                                    value={name}
                                    onChange={(e) => setName(e.target.value)}
                                />
                            </SettingsField>
                            <SettingsField id="security-scheme-description" label={t('common.description')}>
                                <Input
                                    id="security-scheme-description"
                                    value={description}
                                    onChange={(e) => setDescription(e.target.value)}
                                />
                            </SettingsField>
                        </div>

                        <div>
                            <div className="flex flex-wrap items-center justify-between gap-2 pb-3">
                                <span className="text-xs font-semibold text-[var(--text-secondary)]">
                                    {t('ui.securityLevels')}
                                </span>
                                <Button type="button" size="sm" variant="outline" onClick={addLevel}>
                                    <Plus className="h-3.5 w-3.5" />
                                    {t('search.admin.addLevel')}
                                </Button>
                            </div>

                            <div className="divide-y divide-[var(--border-subtle)] border-y border-[var(--border-subtle)]">
                                {levels.map((lv, li) => (
                                    <div key={li} className="space-y-3 py-4">
                                        <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
                                            <Input
                                                value={lv.name}
                                                onChange={(e) =>
                                                    updateLevel(li, (x) => ({ ...x, name: e.target.value }))
                                                }
                                                placeholder={t('ui.levelNamePlaceholder')}
                                                aria-label={t('ui.levelNamePlaceholder')}
                                                className="min-w-0 flex-1 basis-48"
                                            />
                                            <label className="inline-flex shrink-0 cursor-pointer items-center gap-2 py-1.5 text-sm">
                                                <Checkbox
                                                    checked={lv.is_default}
                                                    onCheckedChange={(v) =>
                                                        updateLevel(li, (x) => ({ ...x, is_default: Boolean(v) }))
                                                    }
                                                />
                                                <span>{t('search.admin.defaultLevel')}</span>
                                            </label>
                                            <Button
                                                type="button"
                                                size="icon"
                                                variant="ghost"
                                                title={t('common.remove')}
                                                aria-label={`${t('common.remove')}: ${lv.name}`}
                                                className="text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                                                onClick={() => setLevels((prev) => prev.filter((_, idx) => idx !== li))}
                                            >
                                                <Trash2 className="h-4 w-4" />
                                            </Button>
                                        </div>

                                        <div className="space-y-2 sm:pl-4">
                                            {lv.members.map((m, mi) => {
                                                const subjects = subjectsOf(m.member_type);
                                                return (
                                                    <div key={mi} className="flex items-center gap-2">
                                                        <div className="flex min-w-0 flex-1 flex-col gap-2 sm:flex-row">
                                                            <Select
                                                                value={m.member_type}
                                                                onValueChange={(raw) =>
                                                                    updateMember(li, mi, {
                                                                        member_type: raw as SecurityMemberType,
                                                                        member_id: null,
                                                                    })
                                                                }
                                                            >
                                                                <SelectTrigger
                                                                    className="sm:w-44 sm:shrink-0"
                                                                    aria-label={`${t('common.member')} ${mi + 1}: ${lv.name}`}
                                                                >
                                                                    <SelectValue />
                                                                </SelectTrigger>
                                                                <SelectContent>
                                                                    {(
                                                                        Object.keys(
                                                                            MEMBER_TYPES,
                                                                        ) as SecurityMemberType[]
                                                                    ).map((type) => (
                                                                        <SelectItem key={type} value={type}>
                                                                            {t(MEMBER_TYPES[type])}
                                                                        </SelectItem>
                                                                    ))}
                                                                </SelectContent>
                                                            </Select>

                                                            {subjects && (
                                                                <Select
                                                                    value={
                                                                        m.member_id ? String(m.member_id) : '__none__'
                                                                    }
                                                                    onValueChange={(raw) =>
                                                                        updateMember(li, mi, {
                                                                            ...m,
                                                                            member_id:
                                                                                raw === '__none__' ? null : Number(raw),
                                                                        })
                                                                    }
                                                                >
                                                                    <SelectTrigger
                                                                        className="min-w-0 flex-1 max-sm:flex-none"
                                                                        aria-label={t(MEMBER_TYPES[m.member_type])}
                                                                    >
                                                                        <SelectValue />
                                                                    </SelectTrigger>
                                                                    <SelectContent>
                                                                        <SelectItem value="__none__">
                                                                            {t('common.selectPlaceholder')}
                                                                        </SelectItem>
                                                                        {subjects.map((subject) => (
                                                                            <SelectItem
                                                                                key={subject.id}
                                                                                value={String(subject.id)}
                                                                            >
                                                                                {subject.name}
                                                                            </SelectItem>
                                                                        ))}
                                                                    </SelectContent>
                                                                </Select>
                                                            )}
                                                        </div>

                                                        <Button
                                                            type="button"
                                                            size="icon"
                                                            variant="ghost"
                                                            title={t('common.remove')}
                                                            aria-label={`${t('common.remove')}: ${memberLabel(m.member_type, m.member_id)}`}
                                                            className="shrink-0 text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                                                            onClick={() =>
                                                                updateLevel(li, (x) => ({
                                                                    ...x,
                                                                    members: x.members.filter((_, idx) => idx !== mi),
                                                                }))
                                                            }
                                                        >
                                                            <X className="h-4 w-4" />
                                                        </Button>
                                                    </div>
                                                );
                                            })}
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="ghost"
                                                onClick={() =>
                                                    updateLevel(li, (x) => ({
                                                        ...x,
                                                        members: [
                                                            ...x.members,
                                                            { member_type: 'reporter', member_id: null },
                                                        ],
                                                    }))
                                                }
                                            >
                                                <Plus className="h-3.5 w-3.5" />
                                                {t('search.admin.addMember')}
                                            </Button>
                                        </div>
                                    </div>
                                ))}
                            </div>
                        </div>

                        <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                            <Button type="button" variant="outline" onClick={() => setOpen(false)}>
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
                onOpenChange={(next) => !next && setDeleteTarget(null)}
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
