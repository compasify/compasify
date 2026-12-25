import { Head, router } from '@inertiajs/react';
import { AlertTriangle, Bot, Plus, ShieldOff } from 'lucide-react';
import { useMemo, useState } from 'react';
import { EmptyState } from '@/components/empty/EmptyState';
import {
    SettingsBody,
    SettingsCard,
    SettingsEmpty,
    SettingsField,
    SettingsNote,
    SettingsRow,
    SettingsRows,
} from '@/components/settings/SettingsPrimitives';
import {
    AlertDialog,
    AlertDialogAction,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
} from '@/components/ui/alert-dialog';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { CopyableText } from '@/components/ui/copyable-text';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Tabs, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { useTranslation } from '@/i18n';
import { ProjectSettingsLayout } from '@/layouts/ProjectSettingsLayout';
import { buildJsonHeaders } from '@/lib/http';
import { cn } from '@/lib/utils';
import type { Project } from '@/types/org';

interface Agent {
    account: { id: number; user_id: number; sponsor_id: number | null; skills: string[]; revoked_at: string | null };
    name: string;
    sponsor: string | null;
    scopes: string[] | null;
    expires_at: string | null;
}

interface Props {
    project: Project;
    agents: Agent[];
    roles: { id: number; name: string }[];
    scopes: string[];
    agentRunConsole?: boolean;
}

type AgentFilter = 'active' | 'revoked' | 'all';

function formatExpiry(raw: string | null, locale: string): { label: string; expiringSoon: boolean } | null {
    if (!raw) return null;
    const parsed = new Date(raw);
    if (Number.isNaN(parsed.getTime())) return { label: raw, expiringSoon: false };
    const diffDays = (parsed.getTime() - Date.now()) / (1000 * 60 * 60 * 24);
    return {
        label: parsed.toLocaleDateString(locale),
        expiringSoon: diffDays <= 7,
    };
}

export default function ProjectAgents({ project, agents, roles, scopes }: Props) {
    const { t, locale } = useTranslation();
    const [createOpen, setCreateOpen] = useState(false);
    const [revokeTarget, setRevokeTarget] = useState<Agent | null>(null);
    const [filter, setFilter] = useState<AgentFilter>('active');

    const [name, setName] = useState('');
    const [role, setRole] = useState(roles[0]?.id ? String(roles[0].id) : '');
    const [skills, setSkills] = useState('');
    const [days, setDays] = useState('30');
    const [selected, setSelected] = useState<string[]>([]);
    const [token, setToken] = useState('');
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState('');
    const path = `/projects/${project.id}/agents`;

    const activeAgents = useMemo(() => agents.filter((a) => !a.account.revoked_at), [agents]);
    const revokedAgents = useMemo(() => agents.filter((a) => Boolean(a.account.revoked_at)), [agents]);
    const visibleAgents = filter === 'active' ? activeAgents : filter === 'revoked' ? revokedAgents : agents;

    const apiOrigin = typeof window !== 'undefined' ? window.location.origin : 'https://your-compasify-host';
    const curlSnippet = `curl -H "Authorization: Bearer ${token}" "${apiOrigin}/api/v1/projects/${project.id}/issues"`;

    const canSubmitCreate =
        !busy &&
        name.trim().length > 0 &&
        Boolean(role) &&
        selected.length > 0 &&
        Number.isInteger(Number(days)) &&
        Number(days) >= 1 &&
        Number(days) <= 90;

    async function createAgent(event: React.FormEvent) {
        event.preventDefault();
        if (!canSubmitCreate) return;
        setBusy(true);
        setError('');
        try {
            const response = await fetch(path, {
                method: 'POST',
                credentials: 'same-origin',
                headers: buildJsonHeaders(),
                body: JSON.stringify({
                    name: name.trim(),
                    project_role_id: Number(role),
                    expires_in_days: Number(days),
                    scopes: selected,
                    skills: skills
                        .split(',')
                        .map((s) => s.trim())
                        .filter(Boolean),
                }),
            });
            if (response.status !== 201) {
                const data = await response.json().catch(() => null);
                setError(data?.message || t('projects.agents.error'));
                return;
            }
            const data = await response.json();
            setToken(data.plaintext_token);
            setCreateOpen(false);
            setName('');
            setSkills('');
            setSelected([]);
            router.reload({ only: ['agents'] });
        } catch {
            setError(t('projects.agents.error'));
        } finally {
            setBusy(false);
        }
    }

    async function confirmRevoke() {
        if (!revokeTarget || busy) return;
        const target = revokeTarget;
        setBusy(true);
        setError('');
        try {
            const response = await fetch(`${path}/${target.account.id}`, {
                method: 'DELETE',
                credentials: 'same-origin',
                headers: buildJsonHeaders(),
            });
            if (response.status !== 204) {
                const data = await response.json().catch(() => null);
                setError(data?.message || t('projects.agents.error'));
                return;
            }
            setRevokeTarget(null);
            router.reload({ only: ['agents'] });
        } catch {
            setError(t('projects.agents.error'));
        } finally {
            setBusy(false);
        }
    }

    function toggleScope(scope: string) {
        setSelected((prev) => (prev.includes(scope) ? prev.filter((s) => s !== scope) : [...prev, scope]));
    }

    const openCreate = () => {
        setError('');
        setCreateOpen(true);
    };
    const canCreate = !project.archived_at;

    return (
        <ProjectSettingsLayout
            project={project}
            activeSection="agents"
            onSelectSection={(section) => router.visit(`/projects/${project.id}/settings?section=${section}`)}
            canAdminister
            title={t('projects.agents.title')}
            subtitle={t('projects.agents.subtitle')}
            headerActions={
                canCreate && (
                    <Button
                        type="button"
                        size="sm"
                        disabled={busy || Boolean(token)}
                        onClick={openCreate}
                        data-testid="open-create-agent-btn"
                    >
                        <Plus className="size-4" />
                        {t('projects.agents.sponsorNew')}
                    </Button>
                )
            }
        >
            <Head title={`${project.key} · ${t('projects.agents.title')}`} />

            <div className="space-y-6">
                {token && (
                    <SettingsCard
                        role="status"
                        data-testid="agent-token-reveal"
                        title={t('projects.agents.tokenTitle')}
                        action={
                            <Button type="button" size="sm" variant="outline" onClick={() => setToken('')}>
                                {t('common.close')}
                            </Button>
                        }
                    >
                        <SettingsBody>
                            <SettingsNote tone="warning" icon={AlertTriangle}>
                                {t('projects.agents.tokenWarning')}
                            </SettingsNote>
                            <CopyableText text={token} label={t('projects.agents.tokenTitle')} />
                            <div className="space-y-1.5">
                                <p className="text-xs font-semibold text-[var(--text-secondary)]">
                                    {t('projects.agents.quickConnectTitle')}
                                </p>
                                <CopyableText text={curlSnippet} label={t('projects.agents.quickConnectTitle')} />
                            </div>
                        </SettingsBody>
                    </SettingsCard>
                )}

                {error && !createOpen && (
                    <SettingsNote role="alert" tone="danger" icon={AlertTriangle}>
                        {error}
                    </SettingsNote>
                )}

                {agents.length === 0 ? (
                    <EmptyState
                        variant="automation"
                        title={t('projects.agents.emptyTitle')}
                        description={t('projects.agents.emptyDesc')}
                    />
                ) : (
                    <div className="space-y-4">
                        <Tabs value={filter} onValueChange={(value) => setFilter(value as AgentFilter)}>
                            <TabsList>
                                {(
                                    [
                                        ['active', t('projects.agents.filterActive'), activeAgents.length],
                                        ['revoked', t('projects.agents.filterRevoked'), revokedAgents.length],
                                        ['all', t('projects.agents.filterAll'), agents.length],
                                    ] as const
                                ).map(([id, label, count]) => (
                                    <TabsTrigger key={id} value={id} className="gap-1.5">
                                        {label}
                                        <span className="text-xs text-[var(--text-muted)] tabular-nums">{count}</span>
                                    </TabsTrigger>
                                ))}
                            </TabsList>
                        </Tabs>
                        <SettingsCard>
                            {visibleAgents.length === 0 ? (
                                <SettingsEmpty className="border-t-0">
                                    {t(
                                        filter === 'revoked'
                                            ? 'projects.agents.noneRevoked'
                                            : 'projects.agents.noneActive',
                                    )}
                                </SettingsEmpty>
                            ) : (
                                <SettingsRows className="border-t-0">
                                    {visibleAgents.map((agent) => (
                                        <AgentRow
                                            key={agent.account.id}
                                            agent={agent}
                                            locale={locale}
                                            disabled={busy || Boolean(token)}
                                            onRevoke={() => setRevokeTarget(agent)}
                                        />
                                    ))}
                                </SettingsRows>
                            )}
                        </SettingsCard>
                    </div>
                )}
            </div>

            {/* Sponsor New Agent Dialog */}
            <Dialog open={createOpen} onOpenChange={setCreateOpen}>
                <DialogContent className="sm:max-w-lg">
                    <DialogHeader>
                        <DialogTitle>{t('projects.agents.sponsorNew')}</DialogTitle>
                        <DialogDescription>{t('projects.agents.description')}</DialogDescription>
                    </DialogHeader>

                    <form onSubmit={createAgent} className="space-y-4">
                        {error && (
                            <SettingsNote role="alert" tone="danger" icon={AlertTriangle}>
                                {error}
                            </SettingsNote>
                        )}

                        <div className="grid gap-4 sm:grid-cols-2">
                            <SettingsField id="agent-name" label={t('common.name')}>
                                <Input
                                    id="agent-name"
                                    maxLength={80}
                                    value={name}
                                    onChange={(e) => setName(e.target.value)}
                                    placeholder={t('projects.agents.namePlaceholder')}
                                    required
                                />
                            </SettingsField>

                            <SettingsField id="agent-role" label={t('projects.agents.role')}>
                                <Select value={role} onValueChange={setRole}>
                                    <SelectTrigger id="agent-role">
                                        <SelectValue placeholder={t('common.selectPlaceholder')} />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {roles.map((r) => (
                                            <SelectItem key={r.id} value={String(r.id)}>
                                                {r.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </SettingsField>
                        </div>

                        <div className="grid gap-4 sm:grid-cols-2">
                            <SettingsField id="agent-skills" label={t('projects.agents.skills')}>
                                <Input
                                    id="agent-skills"
                                    value={skills}
                                    onChange={(e) => setSkills(e.target.value)}
                                    placeholder={t('projects.agents.skillsPlaceholder')}
                                />
                            </SettingsField>

                            <SettingsField id="agent-days" label={t('projects.agents.days')}>
                                <Input
                                    id="agent-days"
                                    type="number"
                                    min={1}
                                    max={90}
                                    value={days}
                                    onChange={(e) => setDays(e.target.value)}
                                />
                                <div className="flex flex-wrap items-center gap-1 pt-0.5">
                                    {['7', '30', '60', '90'].map((preset) => (
                                        <button
                                            key={preset}
                                            type="button"
                                            onClick={() => setDays(preset)}
                                            className={cn(
                                                'cursor-pointer rounded border px-2 py-0.5 text-xs transition-colors focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:outline-none',
                                                days === preset
                                                    ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                                    : 'border-[var(--border-default)] text-[var(--text-muted)] hover:bg-[var(--bg-hover)]',
                                            )}
                                        >
                                            {t('projects.agents.daysPreset', { count: preset })}
                                        </button>
                                    ))}
                                </div>
                            </SettingsField>
                        </div>

                        <div className="space-y-2">
                            <div className="flex items-center justify-between gap-2">
                                <Label>{t('projects.agents.scopes')}</Label>
                                <div className="flex items-center gap-2">
                                    <button
                                        type="button"
                                        onClick={() => setSelected([...scopes])}
                                        className="cursor-pointer text-xs font-medium text-[var(--accent-fg)] hover:underline"
                                    >
                                        {t('projects.agents.selectAllScopes')}
                                    </button>
                                    <span className="text-[var(--border-strong)]">·</span>
                                    <button
                                        type="button"
                                        onClick={() => setSelected([])}
                                        className="cursor-pointer text-xs text-[var(--text-muted)] hover:underline"
                                    >
                                        {t('projects.agents.clearScopes')}
                                    </button>
                                </div>
                            </div>
                            <div className="grid max-h-44 gap-1 overflow-y-auto rounded-md border border-[var(--border-default)] p-2 scrollbar-thin sm:grid-cols-2">
                                {scopes.map((scope) => (
                                    <label
                                        key={scope}
                                        className="flex cursor-pointer items-center gap-2 rounded px-1.5 py-1 text-xs hover:bg-[var(--bg-hover)]"
                                    >
                                        <Checkbox
                                            checked={selected.includes(scope)}
                                            onCheckedChange={() => toggleScope(scope)}
                                        />
                                        <span className="truncate font-mono text-xs">{scope}</span>
                                    </label>
                                ))}
                            </div>
                        </div>

                        <div className="flex flex-col-reverse gap-2 pt-1 sm:flex-row sm:justify-end">
                            <Button type="button" variant="outline" onClick={() => setCreateOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={!canSubmitCreate}>
                                {busy ? t('common.saving') : t('common.create')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            {/* Revoke Confirmation Dialog */}
            <AlertDialog open={Boolean(revokeTarget)} onOpenChange={(open) => !open && setRevokeTarget(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('projects.agents.revokeTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>
                            {revokeTarget ? t('projects.agents.confirm', { name: revokeTarget.name }) : ''}
                        </AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction onClick={() => void confirmRevoke()}>
                            {t('projects.agents.revokeAction')}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </ProjectSettingsLayout>
    );
}

const VISIBLE_SCOPES = 5;

function AgentRow({
    agent,
    locale,
    disabled,
    onRevoke,
}: {
    agent: Agent;
    locale: string;
    disabled: boolean;
    onRevoke: () => void;
}) {
    const { t } = useTranslation();
    const [allScopes, setAllScopes] = useState(false);
    const expiry = formatExpiry(agent.expires_at, locale);
    const revoked = Boolean(agent.account.revoked_at);
    const scopes = agent.scopes ?? [];
    const hidden = allScopes ? 0 : Math.max(0, scopes.length - VISIBLE_SCOPES);

    return (
        <SettingsRow
            icon={Bot}
            inactive={revoked}
            data-testid={`agent-card-${agent.account.id}`}
            title={agent.name}
            meta={
                <>
                    <span className="font-mono text-xs font-normal text-[var(--text-muted)]">#{agent.account.id}</span>
                    {revoked && <Badge>{t('projects.agents.revoked')}</Badge>}
                </>
            }
            description={
                <span className="flex flex-wrap gap-x-3 gap-y-0.5">
                    <span>
                        {t('projects.agents.sponsor')}: {agent.sponsor ?? '—'}
                    </span>
                    {expiry && !revoked && (
                        <span className={cn(expiry.expiringSoon && 'font-medium text-[var(--warning-fg)]')}>
                            {t('projects.agents.expiresLabel', { date: expiry.label })}
                        </span>
                    )}
                    {agent.account.skills.length > 0 && <span>{agent.account.skills.join(', ')}</span>}
                </span>
            }
            actions={
                !revoked && (
                    <Button
                        type="button"
                        size="icon"
                        variant="ghost"
                        className="text-[var(--text-muted)] hover:bg-[var(--danger-bg)] hover:text-[var(--danger-fg)]"
                        disabled={disabled}
                        title={t('projects.agents.revoke')}
                        aria-label={`${t('projects.agents.revoke')}: ${agent.name}`}
                        onClick={onRevoke}
                    >
                        <ShieldOff className="size-4" />
                    </Button>
                )
            }
        >
            {scopes.length > 0 && !revoked && (
                <div className="mt-2 flex flex-wrap items-center gap-1.5 pl-12">
                    {scopes.slice(0, scopes.length - hidden).map((scope) => (
                        <code
                            key={scope}
                            className="rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 font-mono text-[11px] text-[var(--text-secondary)]"
                        >
                            {scope}
                        </code>
                    ))}
                    {hidden > 0 && (
                        <button
                            type="button"
                            className="cursor-pointer rounded text-xs text-[var(--accent-fg)] hover:underline focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:outline-none"
                            onClick={() => setAllScopes(true)}
                        >
                            {t('projects.agents.moreScopes', { count: hidden })}
                        </button>
                    )}
                </div>
            )}
        </SettingsRow>
    );
}
