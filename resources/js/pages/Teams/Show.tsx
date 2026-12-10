import { Head, Link, router, useForm } from '@inertiajs/react';
import { ArrowLeft, Trash2, UserPlus } from 'lucide-react';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import { getInitials } from '@/lib/utils';
import type { UserSummary } from '@/types/auth';
import type { TeamSummaryDto } from '@/types/org';

export default function TeamShow({
    team,
    orgUsers,
    canManage,
}: {
    team: TeamSummaryDto;
    orgUsers: UserSummary[];
    canManage: boolean;
}) {
    const { t } = useTranslation();
    const addForm = useForm({
        user_id: orgUsers[0]?.id ? String(orgUsers[0].id) : '',
        role: 'member',
    });

    const submitAdd = (e: React.FormEvent) => {
        e.preventDefault();
        if (!addForm.data.user_id) return;
        router.post(`/teams/${team.id}/members`, {
            user_id: Number(addForm.data.user_id),
            role: addForm.data.role,
        });
    };

    return (
        <AppShell>
            <Head title={team.name} />
            <div className="space-y-6">
                <div className="flex items-center justify-between">
                    <div className="flex items-center gap-3">
                        <Button asChild variant="ghost" size="icon">
                            <Link href="/teams" aria-label={t('common.back')}>
                                <ArrowLeft className="h-4 w-4" />
                            </Link>
                        </Button>
                        <span
                            className="flex h-10 w-10 items-center justify-center rounded-lg text-sm font-bold text-white"
                            style={{ backgroundColor: team.avatar_color }}
                        >
                            {team.name.slice(0, 2).toUpperCase()}
                        </span>
                        <div>
                            <h1 className="text-xl font-bold">{team.name}</h1>
                            <p className="text-xs font-mono text-[var(--text-muted)]">@{team.handle}</p>
                        </div>
                    </div>

                    {canManage && (
                        <Button
                            type="button"
                            size="sm"
                            variant="destructive"
                            onClick={() => router.delete(`/teams/${team.id}`)}
                        >
                            <Trash2 className="h-4 w-4" />
                            <span>{t('teams.deleteTeam')}</span>
                        </Button>
                    )}
                </div>

                {team.description && <p className="text-sm text-[var(--text-secondary)]">{team.description}</p>}

                <Card>
                    <CardHeader>
                        <CardTitle>{t('teams.membersTitle')}</CardTitle>
                        <CardDescription>
                            {team.member_count} {t('common.member').toLowerCase()}
                        </CardDescription>
                    </CardHeader>
                    <CardContent className="space-y-4">
                        {canManage && orgUsers.length > 0 && (
                            <form onSubmit={submitAdd} className="flex flex-wrap items-center gap-2">
                                <div className="w-64">
                                    <Select
                                        value={addForm.data.user_id}
                                        onValueChange={(val) => addForm.setData('user_id', val)}
                                    >
                                        <SelectTrigger>
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            {orgUsers.map((u) => (
                                                <SelectItem key={u.id} value={String(u.id)}>
                                                    {u.name} ({u.email})
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>
                                <div className="w-32">
                                    <Select
                                        value={addForm.data.role}
                                        onValueChange={(val) => addForm.setData('role', val)}
                                    >
                                        <SelectTrigger>
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="member">{t('common.member')}</SelectItem>
                                            <SelectItem value="lead">{t('common.lead')}</SelectItem>
                                        </SelectContent>
                                    </Select>
                                </div>
                                <Button type="submit" size="sm">
                                    <UserPlus className="h-4 w-4" />
                                    <span>{t('teams.addMember')}</span>
                                </Button>
                            </form>
                        )}

                        {team.members.length === 0 ? (
                            <p className="text-sm text-[var(--text-muted)]">{t('teams.noMembers')}</p>
                        ) : (
                            <div className="divide-y divide-[var(--border-subtle)]">
                                {team.members.map((m) => (
                                    <div key={m.id} className="flex items-center justify-between py-2.5">
                                        <div className="flex items-center gap-3">
                                            <Avatar className="h-8 w-8">
                                                {m.avatar_url && <AvatarImage src={m.avatar_url} alt={m.name} />}
                                                <AvatarFallback className="text-xs">
                                                    {getInitials(m.name)}
                                                </AvatarFallback>
                                            </Avatar>
                                            <div>
                                                <p className="text-sm font-medium">{m.name}</p>
                                                <p className="text-xs text-[var(--text-muted)]">{m.email}</p>
                                            </div>
                                        </div>
                                        <div className="flex items-center gap-2">
                                            <Badge variant={m.role === 'lead' ? 'primary' : 'default'}>
                                                {m.role === 'lead' ? t('common.lead') : t('common.member')}
                                            </Badge>
                                            {canManage && (
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant="ghost"
                                                    onClick={() =>
                                                        router.delete(`/teams/${team.id}/members/${m.user_id}`)
                                                    }
                                                >
                                                    {t('common.remove')}
                                                </Button>
                                            )}
                                        </div>
                                    </div>
                                ))}
                            </div>
                        )}
                    </CardContent>
                </Card>
            </div>
        </AppShell>
    );
}
