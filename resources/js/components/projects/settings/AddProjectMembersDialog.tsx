import { router } from '@inertiajs/react';
import { Search, Users, X } from 'lucide-react';
import { type FormEvent, type KeyboardEvent, useMemo, useState } from 'react';
import { SettingsField } from '@/components/settings/SettingsPrimitives';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { serverMessage } from '@/i18n/server-messages';
import { cn, getInitials, stripDiacritics } from '@/lib/utils';
import type { UserSummary } from '@/types/auth';
import type { GroupDto, ProjectRole, RoleAssignmentDto } from '@/types/org';

/** Rows drawn at once; searching narrows a longer list. */
const MAX_ROWS = 100;

interface Candidate {
    key: string;
    id: number;
    type: 'user' | 'group';
    name: string;
    detail: string;
    avatarUrl: string | null;
    searchText: string;
    roleIds: number[];
    roleNames: string;
}

const fold = (text: string) => stripDiacritics(text).toLowerCase();

/** Finds people and groups of the organization and gives all the chosen ones a role. Mount it only while open. */
export function AddProjectMembersDialog({
    projectId,
    roles,
    users,
    groups,
    roleAssignments,
    onClose,
}: {
    projectId: number;
    roles: ProjectRole[];
    users: UserSummary[];
    groups: Pick<GroupDto, 'id' | 'name'>[];
    roleAssignments: RoleAssignmentDto[];
    onClose: () => void;
}) {
    const { t, locale } = useTranslation();
    const [query, setQuery] = useState('');
    const [chosenKeys, setChosenKeys] = useState<string[]>([]);
    // Never starts on the first role, which is the administrators'.
    const [roleId, setRoleId] = useState(() => String(roles.find((role) => role.name === 'Developers')?.id ?? ''));
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);

    const candidates = useMemo<Candidate[]>(() => {
        const build = (
            type: Candidate['type'],
            id: number,
            name: string,
            detail: string,
            avatarUrl: string | null,
        ): Candidate => {
            const held = roleAssignments.filter((a) => a.subject_type === type && a.subject_id === id);
            return {
                key: `${type}-${id}`,
                id,
                type,
                name,
                detail,
                avatarUrl,
                searchText: fold(`${name} ${detail}`),
                roleIds: held.map((a) => a.project_role_id),
                roleNames: held.map((a) => a.role_name).join(', '),
            };
        };
        return [
            // Agents get their role on the project agents page.
            ...users
                .filter((user) => user.auth_source !== 'agent')
                .map((user) => build('user', user.id, user.name, user.email, user.avatar_url)),
            ...groups.map((group) => build('group', group.id, group.name, t('projects.subjectGroup'), null)),
        ].sort(
            (a, b) =>
                Number(a.roleIds.length > 0) - Number(b.roleIds.length > 0) ||
                Number(a.type === 'group') - Number(b.type === 'group') ||
                a.name.localeCompare(b.name, locale),
        );
    }, [users, groups, roleAssignments, locale, t]);

    const hasRole = (candidate: Candidate) => candidate.roleIds.includes(Number(roleId));
    const chosen = candidates.filter((candidate) => chosenKeys.includes(candidate.key) && !hasRole(candidate));
    const words = fold(query).split(/\s+/).filter(Boolean);
    const matches = candidates.filter((candidate) => words.every((word) => candidate.searchText.includes(word)));
    // Groups and people who already have a role are only ever chosen one by one.
    const newPeople = matches.filter((candidate) => candidate.type === 'user' && candidate.roleIds.length === 0);
    const allChosen = newPeople.length > 0 && newPeople.every((candidate) => chosenKeys.includes(candidate.key));

    const toggle = (key: string) =>
        setChosenKeys((keys) => (keys.includes(key) ? keys.filter((one) => one !== key) : [...keys, key]));

    const toggleAll = () => {
        const keys = newPeople.map((candidate) => candidate.key);
        setChosenKeys((current) =>
            allChosen ? current.filter((key) => !keys.includes(key)) : [...new Set([...current, ...keys])],
        );
    };

    const onSearchKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
        if (event.key !== 'Enter' || event.nativeEvent.isComposing) return;
        event.preventDefault();
        const first = matches.find((candidate) => !hasRole(candidate) && !chosenKeys.includes(candidate.key));
        if (!query.trim() || !first) return;
        toggle(first.key);
        setQuery('');
    };

    const submit = (event: FormEvent) => {
        event.preventDefault();
        if (!roleId || chosen.length === 0 || busy) return;
        const idsOf = (type: Candidate['type']) => chosen.filter((one) => one.type === type).map((one) => one.id);
        router.post(
            `/projects/${projectId}/members`,
            { project_role_id: Number(roleId), user_ids: idsOf('user'), group_ids: idsOf('group') },
            {
                preserveScroll: true,
                onStart: () => {
                    setBusy(true);
                    setError(null);
                },
                onSuccess: onClose,
                onError: (errors) => {
                    const first = Object.values(errors)[0];
                    setError(typeof first === 'string' ? serverMessage(first, locale) : t('errors.serverErrorTitle'));
                },
                onFinish: () => setBusy(false),
            },
        );
    };

    return (
        <Dialog open onOpenChange={(open) => !open && onClose()}>
            <DialogContent
                header={
                    <DialogHeader>
                        <DialogTitle>{t('projects.addMembers.title')}</DialogTitle>
                        <DialogDescription>{t('projects.addMembers.help')}</DialogDescription>
                    </DialogHeader>
                }
            >
                <form onSubmit={submit} className="space-y-4" data-testid="add-project-members">
                    <div className="space-y-2">
                        <div className="relative">
                            <Search className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-[var(--text-muted)]" />
                            <Input
                                value={query}
                                autoFocus
                                autoComplete="off"
                                onChange={(event) => setQuery(event.target.value)}
                                onKeyDown={onSearchKeyDown}
                                placeholder={t('projects.addMembers.search')}
                                aria-label={t('projects.addMembers.search')}
                                className="pl-9"
                                data-testid="add-members-search"
                            />
                        </div>

                        {chosen.length > 0 && (
                            <ul className="flex max-h-24 flex-wrap gap-1.5 overflow-y-auto scrollbar-thin">
                                {chosen.map((candidate) => (
                                    <li
                                        key={candidate.key}
                                        className="flex max-w-full min-w-0 items-center gap-1 rounded-full bg-[var(--accent-subtle)] py-0.5 pr-1 pl-2.5 text-xs text-[var(--accent-fg)]"
                                    >
                                        <span className="truncate">{candidate.name}</span>
                                        <button
                                            type="button"
                                            className="cursor-pointer rounded-full p-0.5 hover:bg-[var(--bg-hover)]"
                                            aria-label={t('projects.addMembers.unselect', { name: candidate.name })}
                                            onClick={() => toggle(candidate.key)}
                                        >
                                            <X className="size-3" />
                                        </button>
                                    </li>
                                ))}
                            </ul>
                        )}

                        <div className="flex min-h-7 items-center justify-between gap-2 text-xs text-[var(--text-muted)]">
                            <span aria-live="polite">
                                {t('projects.addMembers.selected', { count: String(chosen.length) })}
                            </span>
                            {newPeople.length > 1 && (
                                <Button
                                    type="button"
                                    variant="ghost"
                                    size="sm"
                                    onClick={toggleAll}
                                    data-testid="add-members-select-all"
                                >
                                    {allChosen
                                        ? t('projects.addMembers.clearAll')
                                        : t('projects.addMembers.selectAll', { count: String(newPeople.length) })}
                                </Button>
                            )}
                        </div>

                        <ul className="h-64 overflow-y-auto scrollbar-thin">
                            {matches.length === 0 && (
                                <li className="p-2 text-sm text-[var(--text-muted)]">{t('common.noResults')}</li>
                            )}
                            {matches.slice(0, MAX_ROWS).map((candidate) => {
                                const held = hasRole(candidate);
                                return (
                                    <li key={candidate.key}>
                                        <label
                                            className={cn(
                                                'flex items-center gap-2.5 rounded-md px-2 py-1.5 text-sm max-sm:min-h-11',
                                                held ? 'opacity-50' : 'cursor-pointer hover:bg-[var(--bg-hover)]',
                                            )}
                                            data-testid="add-members-option"
                                        >
                                            <Checkbox
                                                checked={held || chosenKeys.includes(candidate.key)}
                                                disabled={held}
                                                onCheckedChange={() => toggle(candidate.key)}
                                                aria-label={candidate.name}
                                            />
                                            <Avatar className="size-7 text-[10px]" aria-hidden="true">
                                                {candidate.avatarUrl && (
                                                    <AvatarImage src={candidate.avatarUrl} alt="" />
                                                )}
                                                <AvatarFallback className="bg-[var(--accent-subtle)] text-[length:inherit] text-[var(--accent-fg)]">
                                                    {candidate.type === 'group' ? (
                                                        <Users className="size-3.5" />
                                                    ) : (
                                                        getInitials(candidate.name)
                                                    )}
                                                </AvatarFallback>
                                            </Avatar>
                                            <span className="min-w-0 flex-1">
                                                <span className="block truncate">{candidate.name}</span>
                                                <span className="block truncate text-xs text-[var(--text-muted)]">
                                                    {candidate.detail}
                                                </span>
                                            </span>
                                            {candidate.roleNames && (
                                                <span className="max-w-36 truncate text-xs text-[var(--text-muted)]">
                                                    {candidate.roleNames}
                                                </span>
                                            )}
                                        </label>
                                    </li>
                                );
                            })}
                            {matches.length > MAX_ROWS && (
                                <li className="p-2 text-xs text-[var(--text-muted)]">
                                    {t('projects.addMembers.more', { count: String(matches.length - MAX_ROWS) })}
                                </li>
                            )}
                        </ul>
                    </div>

                    <SettingsField id="add-members-role" label={t('projects.access.roleCol')}>
                        <Select value={roleId} onValueChange={setRoleId}>
                            <SelectTrigger id="add-members-role">
                                <SelectValue placeholder={t('projects.header.selectRole')} />
                            </SelectTrigger>
                            <SelectContent>
                                {roles.map((role) => (
                                    <SelectItem key={role.id} value={String(role.id)}>
                                        {role.name}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>
                    </SettingsField>

                    {error && (
                        <p role="alert" className="text-sm text-[var(--danger-fg)]">
                            {error}
                        </p>
                    )}

                    <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                        <Button type="button" variant="outline" onClick={onClose}>
                            {t('common.cancel')}
                        </Button>
                        <Button
                            type="submit"
                            disabled={busy || !roleId || chosen.length === 0}
                            data-testid="add-members-submit"
                        >
                            {t('projects.addMembers.title')}
                            {chosen.length > 0 && ` (${chosen.length})`}
                        </Button>
                    </div>
                </form>
            </DialogContent>
        </Dialog>
    );
}
