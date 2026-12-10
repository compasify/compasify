import { Head, Link, useForm } from '@inertiajs/react';
import { Plus, Users } from 'lucide-react';
import { useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Dialog, DialogContent, DialogHeader, DialogTitle, DialogTrigger } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import type { Organization, TeamSummaryDto } from '@/types/org';

export default function TeamsIndex({ organization, teams }: { organization: Organization; teams: TeamSummaryDto[] }) {
    const { t } = useTranslation();
    const [open, setOpen] = useState(false);
    const form = useForm({
        name: '',
        handle: '',
        description: '',
        avatar_color: '#0C66E4',
    });

    const submit = (e: React.FormEvent) => {
        e.preventDefault();
        form.post('/teams', {
            onSuccess: () => {
                form.reset();
                setOpen(false);
            },
        });
    };

    return (
        <AppShell>
            <Head title={t('teams.title')} />
            <div className="space-y-6">
                <div className="flex items-center justify-between">
                    <div>
                        <h1 className="text-2xl font-bold tracking-tight">{t('teams.title')}</h1>
                        <p className="text-sm text-[var(--text-muted)]">
                            {t('teams.subtitle', { org: organization.name })}
                        </p>
                    </div>

                    <Dialog open={open} onOpenChange={setOpen}>
                        <DialogTrigger asChild>
                            <Button size="sm" data-testid="create-team-btn">
                                <Plus className="h-4 w-4" />
                                <span>{t('teams.createTeam')}</span>
                            </Button>
                        </DialogTrigger>
                        <DialogContent>
                            <DialogHeader>
                                <DialogTitle>{t('teams.createTeam')}</DialogTitle>
                            </DialogHeader>
                            <form onSubmit={submit} className="space-y-3.5">
                                <div className="space-y-1">
                                    <Label htmlFor="team-name">{t('teams.nameLabel')}</Label>
                                    <Input
                                        id="team-name"
                                        value={form.data.name}
                                        onChange={(e) => form.setData('name', e.target.value)}
                                        required
                                    />
                                    {form.errors.name && (
                                        <p className="text-xs text-[var(--danger-fg)]">{form.errors.name}</p>
                                    )}
                                </div>
                                <div className="space-y-1">
                                    <Label htmlFor="team-handle">{t('teams.handleLabel')}</Label>
                                    <Input
                                        id="team-handle"
                                        value={form.data.handle}
                                        onChange={(e) => form.setData('handle', e.target.value)}
                                        placeholder="team-backend"
                                    />
                                    <p className="text-[11px] text-[var(--text-muted)]">{t('teams.handleHint')}</p>
                                    {form.errors.handle && (
                                        <p className="text-xs text-[var(--danger-fg)]">{form.errors.handle}</p>
                                    )}
                                </div>
                                <div className="space-y-1">
                                    <Label htmlFor="team-desc">{t('common.description')}</Label>
                                    <Textarea
                                        id="team-desc"
                                        value={form.data.description}
                                        onChange={(e) => form.setData('description', e.target.value)}
                                        rows={2}
                                    />
                                </div>
                                <div className="flex justify-end gap-2 pt-2">
                                    <Button type="button" variant="ghost" onClick={() => setOpen(false)}>
                                        {t('common.cancel')}
                                    </Button>
                                    <Button type="submit" disabled={form.processing}>
                                        {t('common.create')}
                                    </Button>
                                </div>
                            </form>
                        </DialogContent>
                    </Dialog>
                </div>

                {teams.length === 0 ? (
                    <Card>
                        <CardContent className="flex flex-col items-center justify-center py-12 text-center gap-2">
                            <Users className="h-8 w-8 text-[var(--text-muted)]" />
                            <p className="text-sm text-[var(--text-muted)]">{t('yourWork.noTeams')}</p>
                        </CardContent>
                    </Card>
                ) : (
                    <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
                        {teams.map((team) => (
                            <Link key={team.id} href={`/teams/${team.id}`}>
                                <Card className="h-full transition-colors hover:border-[var(--accent-primary)]">
                                    <CardHeader className="flex-row items-start gap-3 space-y-0">
                                        <span
                                            className="flex h-10 w-10 shrink-0 items-center justify-center rounded-lg text-xs font-bold text-white"
                                            style={{ backgroundColor: team.avatar_color }}
                                        >
                                            {team.name.slice(0, 2).toUpperCase()}
                                        </span>
                                        <div className="min-w-0 flex-1">
                                            <CardTitle className="truncate text-base">{team.name}</CardTitle>
                                            <CardDescription className="font-mono text-xs">
                                                @{team.handle}
                                            </CardDescription>
                                        </div>
                                        <Badge>{team.member_count}</Badge>
                                    </CardHeader>
                                    <CardContent>
                                        <p className="line-clamp-2 text-xs text-[var(--text-muted)]">
                                            {team.description || 'Cross-project team'}
                                        </p>
                                    </CardContent>
                                </Card>
                            </Link>
                        ))}
                    </div>
                )}
            </div>
        </AppShell>
    );
}
