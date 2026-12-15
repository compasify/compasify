import { Head, router, usePage } from '@inertiajs/react';
import { Lock, Plus, Trash2 } from 'lucide-react';
import { useState } from 'react';
import { EmptyState } from '@/components/empty/EmptyState';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { OrgAdminLayout } from '@/layouts/OrgAdminLayout';
import { useTranslation } from '@/i18n';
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

export default function AdminSecuritySchemes() {
    const { t } = useTranslation();
    const { schemes, users, groups, roles, canManage } = usePage<SecuritySchemesPageProps>().props;

    const [open, setOpen] = useState(false);
    const [editing, setEditing] = useState<IssueSecuritySchemeDto | null>(null);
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

    const addMember = (levelIdx: number) => {
        setLevels((prev) =>
            prev.map((lv, idx) =>
                idx === levelIdx
                    ? { ...lv, members: [...lv.members, { member_type: 'reporter', member_id: null }] }
                    : lv,
            ),
        );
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

            <div className="mx-auto max-w-5xl space-y-5 px-4 py-6 sm:px-6">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div>
                        <h1 className="text-xl font-semibold text-[var(--text-primary)]">
                            {t('search.admin.securitySchemesTitle')}
                        </h1>
                        <p className="text-xs text-[var(--text-muted)]">{t('search.admin.securitySchemesSubtitle')}</p>
                    </div>
                    {canManage && (
                        <Button size="sm" onClick={openCreate} className="gap-1.5 text-xs">
                            <Plus className="h-3.5 w-3.5" />
                            {t('search.admin.newSecurityScheme')}
                        </Button>
                    )}
                </div>

                <div className="space-y-3">
                    {schemes.length === 0 ? (
                        <EmptyState
                            variant="generic"
                            title={t('ui.noSecuritySchemes')}
                            description={t('search.admin.securitySchemesSubtitle')}
                            actionLabel={canManage ? t('search.admin.newSecurityScheme') : undefined}
                            onAction={canManage ? openCreate : undefined}
                        />
                    ) : (
                        schemes.map((s) => (
                            <div
                                key={s.id}
                                className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4 shadow-xs"
                            >
                                <div className="flex items-start justify-between gap-3">
                                    <div>
                                        <div className="flex items-center gap-2 text-sm font-semibold">
                                            <Lock className="h-4 w-4 text-amber-500" />
                                            <span>{s.name}</span>
                                        </div>
                                        {s.description && (
                                            <p className="mt-0.5 text-xs text-[var(--text-muted)]">{s.description}</p>
                                        )}
                                    </div>
                                    {canManage && (
                                        <div className="flex items-center gap-1.5">
                                            <Button
                                                size="sm"
                                                variant="outline"
                                                onClick={() => openEdit(s)}
                                                className="h-7 text-xs"
                                            >
                                                {t('common.edit')}
                                            </Button>
                                            <Button
                                                size="sm"
                                                variant="ghost"
                                                className="h-7 w-7 p-0 text-rose-500"
                                                onClick={() =>
                                                    router.delete(`/admin/security-schemes/${s.id}`, {
                                                        preserveScroll: true,
                                                    })
                                                }
                                            >
                                                <Trash2 className="h-3.5 w-3.5" />
                                            </Button>
                                        </div>
                                    )}
                                </div>

                                <div className="mt-3 space-y-2 border-t border-[var(--border-subtle)] pt-3 text-xs">
                                    {(s.levels ?? []).map((lv) => (
                                        <div
                                            key={lv.id}
                                            className="flex flex-wrap items-center justify-between gap-2 rounded-lg bg-[var(--bg-subtle)] px-3 py-2"
                                        >
                                            <div>
                                                <span className="font-semibold">{lv.name}</span>
                                                {lv.is_default && (
                                                    <span className="ml-2 rounded bg-[var(--accent-subtle)] px-1.5 py-0.5 text-[10px] font-medium text-[var(--accent-fg)]">
                                                        {t('search.admin.defaultLevel')}
                                                    </span>
                                                )}
                                            </div>
                                            <div className="text-[11px] text-[var(--text-muted)]">
                                                {(lv.members ?? [])
                                                    .map((m) =>
                                                        m.member_id ? `${m.member_type}:${m.member_id}` : m.member_type,
                                                    )
                                                    .join(', ') || t('ui.noMembers')}
                                            </div>
                                        </div>
                                    ))}
                                </div>
                            </div>
                        ))
                    )}
                </div>
            </div>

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
                    <div className="space-y-3 text-xs">
                        <div>
                            <label className="mb-1 block font-medium">{t('common.name')}</label>
                            <Input value={name} onChange={(e) => setName(e.target.value)} />
                        </div>
                        <div>
                            <label className="mb-1 block font-medium">{t('common.description')}</label>
                            <Input value={description} onChange={(e) => setDescription(e.target.value)} />
                        </div>

                        <div className="space-y-2.5 pt-2">
                            <div className="flex items-center justify-between">
                                <span className="font-semibold">{t('ui.securityLevels')}</span>
                                <Button size="sm" variant="outline" onClick={addLevel} className="h-7 gap-1 text-xs">
                                    <Plus className="h-3 w-3" />
                                    {t('search.admin.addLevel')}
                                </Button>
                            </div>

                            {levels.map((lv, li) => (
                                <div key={li} className="space-y-2 rounded-lg border border-[var(--border-subtle)] p-3">
                                    <div className="flex items-center gap-2">
                                        <Input
                                            value={lv.name}
                                            onChange={(e) =>
                                                setLevels((prev) =>
                                                    prev.map((x, idx) =>
                                                        idx === li ? { ...x, name: e.target.value } : x,
                                                    ),
                                                )
                                            }
                                            placeholder={t('ui.levelNamePlaceholder')}
                                            className="h-8 text-xs"
                                        />
                                        <label className="inline-flex shrink-0 items-center gap-1">
                                            <input
                                                type="checkbox"
                                                checked={lv.is_default}
                                                onChange={(e) =>
                                                    setLevels((prev) =>
                                                        prev.map((x, idx) =>
                                                            idx === li ? { ...x, is_default: e.target.checked } : x,
                                                        ),
                                                    )
                                                }
                                            />
                                            <span>{t('search.admin.defaultLevel')}</span>
                                        </label>
                                        <Button
                                            size="sm"
                                            variant="ghost"
                                            className="h-7 w-7 p-0 text-rose-500"
                                            onClick={() => setLevels((prev) => prev.filter((_, idx) => idx !== li))}
                                        >
                                            <Trash2 className="h-3.5 w-3.5" />
                                        </Button>
                                    </div>

                                    <div className="space-y-1.5 pl-2">
                                        {lv.members.map((m, mi) => (
                                            <div key={mi} className="flex items-center gap-2">
                                                <Select
                                                    value={m.member_type}
                                                    onValueChange={(raw) => {
                                                        const mt = raw as SecurityMemberType;
                                                        setLevels((prev) =>
                                                            prev.map((x, idx) =>
                                                                idx === li
                                                                    ? {
                                                                          ...x,
                                                                          members: x.members.map((mm, mIdx) =>
                                                                              mIdx === mi
                                                                                  ? { member_type: mt, member_id: null }
                                                                                  : mm,
                                                                          ),
                                                                      }
                                                                    : x,
                                                            ),
                                                        );
                                                    }}
                                                >
                                                    <SelectTrigger className="h-7 w-36 text-xs">
                                                        <SelectValue />
                                                    </SelectTrigger>
                                                    <SelectContent>
                                                        <SelectItem value="reporter">{t('issues.reporter')}</SelectItem>
                                                        <SelectItem value="assignee">{t('issues.assignee')}</SelectItem>
                                                        <SelectItem value="project_lead">
                                                            {t('projects.projectLead')}
                                                        </SelectItem>
                                                        <SelectItem value="user">
                                                            {t('projects.subjectUser')}
                                                        </SelectItem>
                                                        <SelectItem value="group">
                                                            {t('projects.subjectGroup')}
                                                        </SelectItem>
                                                        <SelectItem value="project_role">
                                                            {t('notificationSchemes.recipients.project_role')}
                                                        </SelectItem>
                                                    </SelectContent>
                                                </Select>

                                                {(m.member_type === 'user' ||
                                                    m.member_type === 'group' ||
                                                    m.member_type === 'project_role') && (
                                                    <Select
                                                        value={m.member_id ? String(m.member_id) : '__none__'}
                                                        onValueChange={(raw) => {
                                                            const val = raw === '__none__' ? null : Number(raw);
                                                            setLevels((prev) =>
                                                                prev.map((x, idx) =>
                                                                    idx === li
                                                                        ? {
                                                                              ...x,
                                                                              members: x.members.map((mm, mIdx) =>
                                                                                  mIdx === mi
                                                                                      ? { ...mm, member_id: val }
                                                                                      : mm,
                                                                              ),
                                                                          }
                                                                        : x,
                                                                ),
                                                            );
                                                        }}
                                                    >
                                                        <SelectTrigger className="h-7 flex-1 text-xs">
                                                            <SelectValue />
                                                        </SelectTrigger>
                                                        <SelectContent>
                                                            <SelectItem value="__none__">
                                                                {t('common.selectPlaceholder')}
                                                            </SelectItem>
                                                            {m.member_type === 'user' &&
                                                                users.map((u) => (
                                                                    <SelectItem key={u.id} value={String(u.id)}>
                                                                        {u.name}
                                                                    </SelectItem>
                                                                ))}
                                                            {m.member_type === 'group' &&
                                                                groups.map((g) => (
                                                                    <SelectItem key={g.id} value={String(g.id)}>
                                                                        {g.name}
                                                                    </SelectItem>
                                                                ))}
                                                            {m.member_type === 'project_role' &&
                                                                roles.map((r) => (
                                                                    <SelectItem key={r.id} value={String(r.id)}>
                                                                        {r.name}
                                                                    </SelectItem>
                                                                ))}
                                                        </SelectContent>
                                                    </Select>
                                                )}

                                                <Button
                                                    size="sm"
                                                    variant="ghost"
                                                    className="h-6 w-6 p-0 text-rose-500"
                                                    onClick={() =>
                                                        setLevels((prev) =>
                                                            prev.map((x, idx) =>
                                                                idx === li
                                                                    ? {
                                                                          ...x,
                                                                          members: x.members.filter(
                                                                              (_, mIdx) => mIdx !== mi,
                                                                          ),
                                                                      }
                                                                    : x,
                                                            ),
                                                        )
                                                    }
                                                >
                                                    ×
                                                </Button>
                                            </div>
                                        ))}
                                        <Button
                                            size="sm"
                                            variant="ghost"
                                            onClick={() => addMember(li)}
                                            className="h-6 px-2 text-[11px]"
                                        >
                                            + {t('search.admin.addMember')}
                                        </Button>
                                    </div>
                                </div>
                            ))}
                        </div>

                        <div className="flex justify-end gap-2 pt-2">
                            <Button variant="outline" size="sm" onClick={() => setOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button size="sm" onClick={saveScheme}>
                                {t('common.save')}
                            </Button>
                        </div>
                    </div>
                </DialogContent>
            </Dialog>
        </OrgAdminLayout>
    );
}
