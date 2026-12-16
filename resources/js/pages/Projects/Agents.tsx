import { Head, Link, router } from '@inertiajs/react';
import {
    AlertTriangle,
    ArrowLeft,
    Bot,
    Check,
    Clock,
    Copy,
    KeyRound,
    Plus,
    Shield,
    ShieldOff,
    Sparkles,
    Terminal,
    UserCheck,
} from 'lucide-react';
import { useMemo, useState } from 'react';
import { ProjectAvatar } from '@/components/icons/JiraIcons';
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
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Checkbox } from '@/components/ui/checkbox';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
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

function formatExpiry(raw: string | null): { label: string; expiringSoon: boolean } | null {
    if (!raw) return null;
    const parsed = new Date(raw);
    if (Number.isNaN(parsed.getTime())) return { label: raw, expiringSoon: false };
    const diffDays = (parsed.getTime() - Date.now()) / (1000 * 60 * 60 * 24);
    return {
        label: parsed.toLocaleDateString(),
        expiringSoon: diffDays <= 7,
    };
}

export default function ProjectAgents({ project, agents, roles, scopes }: Props) {
    const { t } = useTranslation();
    const [createOpen, setCreateOpen] = useState(false);
    const [revokeTarget, setRevokeTarget] = useState<Agent | null>(null);
    const [filter, setFilter] = useState<AgentFilter>('active');

    const [name, setName] = useState('');
    const [role, setRole] = useState(roles[0]?.id ? String(roles[0].id) : '');
    const [skills, setSkills] = useState('');
    const [days, setDays] = useState('30');
    const [selected, setSelected] = useState<string[]>([]);
    const [token, setToken] = useState('');
    const [copiedToken, setCopiedToken] = useState(false);
    const [copiedSnippet, setCopiedSnippet] = useState(false);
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

    async function copyText(text: string, which: 'token' | 'snippet') {
        try {
            await navigator.clipboard.writeText(text);
            if (which === 'token') {
                setCopiedToken(true);
                setTimeout(() => setCopiedToken(false), 1800);
            } else {
                setCopiedSnippet(true);
                setTimeout(() => setCopiedSnippet(false), 1800);
            }
        } catch {
            // Clipboard unavailable
        }
    }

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

    return (
        <ProjectLayout project={project}>
            <Head title={`${project.key} · ${t('projects.agents.title')}`} />

            <div className="mx-auto max-w-5xl space-y-6">
                {/* Top navigation & enterprise header */}
                <div className="space-y-4 border-b border-[var(--border-subtle)] pb-5">
                    <Link
                        href={`/projects/${project.id}/settings?section=agents`}
                        className="inline-flex items-center gap-1.5 text-xs font-medium text-[var(--text-muted)] transition-colors hover:text-[var(--text-primary)]"
                    >
                        <ArrowLeft className="size-3.5" />
                        <span>{t('projects.agents.backToSettings')}</span>
                    </Link>

                    <div className="flex flex-wrap items-center justify-between gap-4">
                        <div className="flex min-w-0 flex-1 items-center gap-3.5">
                            <ProjectAvatar
                                projectId={project.id}
                                projectKey={project.key}
                                name={project.name}
                                color={project.avatar_color}
                                avatarUrl={project.avatar_url}
                                avatarPath={project.avatar_path}
                                size="lg"
                            />
                            <div className="min-w-0">
                                <div className="flex flex-wrap items-center gap-2">
                                    <h1 className="text-xl font-semibold tracking-tight text-[var(--text-primary)]">
                                        {t('projects.agents.title')}
                                    </h1>
                                    <Badge variant="outline" className="font-mono text-[11px]">
                                        {project.key}
                                    </Badge>
                                </div>
                                <p className="mt-0.5 text-sm text-[var(--text-muted)]">
                                    {t('projects.agents.subtitle')}
                                </p>
                            </div>
                        </div>

                        {!project.archived_at && (
                            <div className="ml-auto shrink-0">
                                <Button
                                    type="button"
                                    size="sm"
                                    disabled={busy || Boolean(token)}
                                    onClick={() => {
                                        setError('');
                                        setCreateOpen(true);
                                    }}
                                    className="gap-1.5"
                                    data-testid="open-create-agent-btn"
                                >
                                    <Plus className="size-4" />
                                    <span>{t('projects.agents.sponsorNew')}</span>
                                </Button>
                            </div>
                        )}
                    </div>
                </div>

                {/* KPI Strip */}
                <div className="grid gap-4 sm:grid-cols-3">
                    <div className="rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-4">
                        <div className="flex items-center justify-between text-xs font-medium text-[var(--text-muted)]">
                            <span>{t('projects.agents.activeCount')}</span>
                            <Bot className="size-4 text-[var(--accent-fg)]" />
                        </div>
                        <p className="mt-2 text-2xl font-bold text-[var(--text-primary)]">{activeAgents.length}</p>
                    </div>
                    <div className="rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-4">
                        <div className="flex items-center justify-between text-xs font-medium text-[var(--text-muted)]">
                            <span>{t('projects.agents.revokedCount')}</span>
                            <ShieldOff className="size-4 text-[var(--text-muted)]" />
                        </div>
                        <p className="mt-2 text-2xl font-bold text-[var(--text-primary)]">{revokedAgents.length}</p>
                    </div>
                    <div className="rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-4">
                        <div className="flex items-center justify-between text-xs font-medium text-[var(--text-muted)]">
                            <span>{t('projects.agents.rolesCount')}</span>
                            <Shield className="size-4 text-[var(--accent-fg)]" />
                        </div>
                        <p className="mt-2 text-2xl font-bold text-[var(--text-primary)]">{roles.length}</p>
                    </div>
                </div>

                {/* One-time Token Reveal Banner */}
                {token && (
                    <Card
                        role="status"
                        className="border-[var(--success-fg)]/40 bg-[var(--success-bg)]/40"
                        data-testid="agent-token-reveal"
                    >
                        <CardHeader className="pb-3">
                            <div className="flex flex-wrap items-center justify-between gap-2">
                                <CardTitle className="flex items-center gap-2 text-base text-[var(--success-fg)]">
                                    <KeyRound className="size-4" />
                                    <span>{t('projects.agents.secret')}</span>
                                </CardTitle>
                                <Button type="button" size="sm" variant="outline" onClick={() => setToken('')}>
                                    {t('common.close')}
                                </Button>
                            </div>
                            <CardDescription className="text-[var(--text-secondary)]">
                                {t('projects.agents.tokenWarning')}
                            </CardDescription>
                        </CardHeader>
                        <CardContent className="space-y-4">
                            <div className="flex items-center gap-2">
                                <Input
                                    id="agent-token"
                                    readOnly
                                    autoComplete="off"
                                    value={token}
                                    onFocus={(e) => e.target.select()}
                                    className="bg-[var(--bg-canvas)] font-mono text-xs"
                                />
                                <Button
                                    type="button"
                                    size="sm"
                                    variant="secondary"
                                    className="shrink-0 gap-1.5"
                                    onClick={() => void copyText(token, 'token')}
                                >
                                    {copiedToken ? (
                                        <>
                                            <Check className="size-3.5 text-[var(--success-fg)]" />
                                            <span>{t('projects.agents.copied')}</span>
                                        </>
                                    ) : (
                                        <>
                                            <Copy className="size-3.5" />
                                            <span>{t('projects.agents.copyToken')}</span>
                                        </>
                                    )}
                                </Button>
                            </div>

                            <div className="space-y-1.5 rounded-md border border-[var(--border-default)] bg-[var(--bg-canvas)] p-3">
                                <div className="flex items-center justify-between gap-2">
                                    <span className="flex items-center gap-1.5 text-xs font-medium text-[var(--text-secondary)]">
                                        <Terminal className="size-3.5 text-[var(--accent-fg)]" />
                                        <span>{t('projects.agents.quickConnectTitle')}</span>
                                    </span>
                                    <Button
                                        type="button"
                                        size="sm"
                                        variant="ghost"
                                        className="h-6 gap-1 px-2 text-[11px]"
                                        onClick={() => void copyText(curlSnippet, 'snippet')}
                                    >
                                        {copiedSnippet ? (
                                            <Check className="size-3 text-[var(--success-fg)]" />
                                        ) : (
                                            <Copy className="size-3" />
                                        )}
                                        <span>
                                            {copiedSnippet
                                                ? t('projects.agents.copied')
                                                : t('projects.agents.copySnippet')}
                                        </span>
                                    </Button>
                                </div>
                                <pre className="overflow-x-auto font-mono text-[11px] text-[var(--text-primary)]">
                                    {curlSnippet}
                                </pre>
                            </div>
                        </CardContent>
                    </Card>
                )}

                {error && !createOpen && (
                    <div
                        role="alert"
                        className="flex items-start gap-2 rounded-lg border border-[var(--danger-fg)]/30 bg-[var(--danger-bg)] px-4 py-3 text-xs text-[var(--danger-fg)]"
                    >
                        <AlertTriangle className="mt-0.5 size-4 shrink-0" />
                        <span>{error}</span>
                    </div>
                )}

                {/* Onboarding / How it works guide */}
                <Card className="bg-[var(--bg-surface)]/70">
                    <CardHeader className="pb-3">
                        <CardTitle className="flex items-center gap-2 text-sm">
                            <Sparkles className="size-4 text-[var(--accent-fg)]" />
                            <span>{t('projects.agents.howItWorksTitle')}</span>
                        </CardTitle>
                        <CardDescription className="text-xs">{t('projects.agents.description')}</CardDescription>
                    </CardHeader>
                    <CardContent className="grid gap-3 sm:grid-cols-3">
                        {[
                            t('projects.agents.guideStep1'),
                            t('projects.agents.guideStep2'),
                            t('projects.agents.guideStep3'),
                        ].map((step, idx) => (
                            <div
                                key={idx}
                                className="rounded-md border border-[var(--border-subtle)] bg-[var(--bg-elevated)] p-3 text-xs leading-relaxed text-[var(--text-secondary)]"
                            >
                                {step}
                            </div>
                        ))}
                    </CardContent>
                </Card>

                {/* Filter tabs + Agents Directory */}
                <div className="space-y-4">
                    <div className="flex flex-wrap items-center justify-between gap-3">
                        <div className="inline-flex rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-1">
                            {(
                                [
                                    {
                                        id: 'active',
                                        label: t('projects.agents.filterActive'),
                                        count: activeAgents.length,
                                    },
                                    {
                                        id: 'revoked',
                                        label: t('projects.agents.filterRevoked'),
                                        count: revokedAgents.length,
                                    },
                                    { id: 'all', label: t('projects.agents.filterAll'), count: agents.length },
                                ] as const
                            ).map((tab) => (
                                <button
                                    key={tab.id}
                                    type="button"
                                    onClick={() => setFilter(tab.id)}
                                    className={cn(
                                        'inline-flex cursor-pointer items-center gap-1.5 rounded-md px-3 py-1 text-xs font-medium transition-colors',
                                        filter === tab.id
                                            ? 'bg-[var(--bg-elevated)] text-[var(--text-primary)] shadow-2xs'
                                            : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]',
                                    )}
                                >
                                    <span>{tab.label}</span>
                                    <span className="rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 text-[10px]">
                                        {tab.count}
                                    </span>
                                </button>
                            ))}
                        </div>
                    </div>

                    {visibleAgents.length === 0 ? (
                        <Card className="border-dashed">
                            <CardContent className="flex flex-col items-center justify-center py-12 text-center">
                                <div className="flex size-11 items-center justify-center rounded-full bg-[var(--accent-subtle)] text-[var(--accent-fg)]">
                                    <Bot className="size-5" />
                                </div>
                                <p className="mt-3 text-sm font-semibold text-[var(--text-primary)]">
                                    {t('projects.agents.emptyTitle')}
                                </p>
                                <p className="mt-1 max-w-md text-xs text-[var(--text-muted)]">
                                    {t('projects.agents.emptyDesc')}
                                </p>
                                {!project.archived_at && filter === 'active' && (
                                    <Button
                                        type="button"
                                        size="sm"
                                        className="mt-4 gap-1.5"
                                        onClick={() => setCreateOpen(true)}
                                    >
                                        <Plus className="size-4" />
                                        <span>{t('projects.agents.sponsorNew')}</span>
                                    </Button>
                                )}
                            </CardContent>
                        </Card>
                    ) : (
                        <div className="space-y-3">
                            {visibleAgents.map((agent) => {
                                const expiry = formatExpiry(agent.expires_at);
                                const isRevoked = Boolean(agent.account.revoked_at);
                                return (
                                    <Card
                                        key={agent.account.id}
                                        className={cn(isRevoked && 'opacity-75')}
                                        data-testid={`agent-card-${agent.account.id}`}
                                    >
                                        <CardContent className="flex flex-col gap-4 p-5 sm:flex-row sm:items-start sm:justify-between">
                                            <div className="min-w-0 flex-1 space-y-2.5">
                                                <div className="flex flex-wrap items-center gap-2">
                                                    <div className="flex size-8 shrink-0 items-center justify-center rounded-lg bg-[var(--accent-subtle)] text-[var(--accent-fg)]">
                                                        <Bot className="size-4" />
                                                    </div>
                                                    <span className="text-sm font-semibold text-[var(--text-primary)]">
                                                        {agent.name}
                                                    </span>
                                                    <Badge variant="outline" className="font-mono text-[10px]">
                                                        #{agent.account.user_id}
                                                    </Badge>
                                                    {isRevoked ? (
                                                        <Badge variant="danger">{t('projects.agents.revoked')}</Badge>
                                                    ) : (
                                                        <Badge variant="success">
                                                            {t('projects.agents.activeBadge')}
                                                        </Badge>
                                                    )}
                                                </div>

                                                <div className="flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-[var(--text-muted)]">
                                                    <span className="inline-flex items-center gap-1">
                                                        <UserCheck className="size-3.5" />
                                                        <span>
                                                            {t('projects.agents.sponsor')}:{' '}
                                                            <strong className="font-medium text-[var(--text-secondary)]">
                                                                {agent.sponsor ?? '—'}
                                                            </strong>
                                                        </span>
                                                    </span>
                                                    {expiry && !isRevoked && (
                                                        <span
                                                            className={cn(
                                                                'inline-flex items-center gap-1',
                                                                expiry.expiringSoon && 'text-[var(--warning-fg)]',
                                                            )}
                                                        >
                                                            <Clock className="size-3.5" />
                                                            <span>
                                                                {t('projects.agents.expiresLabel', {
                                                                    date: expiry.label,
                                                                })}
                                                            </span>
                                                        </span>
                                                    )}
                                                </div>

                                                <div className="flex flex-wrap items-center gap-1.5">
                                                    {agent.account.skills.length > 0 ? (
                                                        agent.account.skills.map((skill) => (
                                                            <Badge
                                                                key={skill}
                                                                variant="default"
                                                                className="text-[11px]"
                                                            >
                                                                {skill}
                                                            </Badge>
                                                        ))
                                                    ) : (
                                                        <span className="text-[11px] text-[var(--text-muted)]">
                                                            {t('projects.agents.noSkills')}
                                                        </span>
                                                    )}
                                                </div>

                                                {agent.scopes && agent.scopes.length > 0 && (
                                                    <div className="flex flex-wrap gap-1.5 pt-1">
                                                        {agent.scopes.map((scope) => (
                                                            <code
                                                                key={scope}
                                                                className="rounded border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-1.5 py-0.5 font-mono text-[10.5px] text-[var(--text-secondary)]"
                                                            >
                                                                {scope}
                                                            </code>
                                                        ))}
                                                    </div>
                                                )}
                                            </div>

                                            <div className="flex shrink-0 items-center gap-2">
                                                {!isRevoked && (
                                                    <Button
                                                        type="button"
                                                        size="sm"
                                                        variant="outline"
                                                        className="text-[var(--danger-fg)] hover:bg-[var(--danger-bg)] hover:text-[var(--danger-fg)]"
                                                        disabled={busy || Boolean(token)}
                                                        onClick={() => setRevokeTarget(agent)}
                                                    >
                                                        <ShieldOff className="mr-1.5 size-3.5" />
                                                        <span>{t('projects.agents.revoke')}</span>
                                                    </Button>
                                                )}
                                            </div>
                                        </CardContent>
                                    </Card>
                                );
                            })}
                        </div>
                    )}
                </div>
            </div>

            {/* Sponsor New Agent Dialog */}
            <Dialog open={createOpen} onOpenChange={setCreateOpen}>
                <DialogContent className="sm:max-w-lg">
                    <DialogHeader>
                        <DialogTitle className="flex items-center gap-2">
                            <Bot className="size-4 text-[var(--accent-fg)]" />
                            <span>{t('projects.agents.sponsorNew')}</span>
                        </DialogTitle>
                        <DialogDescription>{t('projects.agents.description')}</DialogDescription>
                    </DialogHeader>

                    <form onSubmit={createAgent} className="space-y-4">
                        {error && (
                            <div
                                role="alert"
                                className="rounded-md border border-[var(--danger-fg)]/30 bg-[var(--danger-bg)] px-3 py-2 text-xs text-[var(--danger-fg)]"
                            >
                                {error}
                            </div>
                        )}

                        <div className="grid gap-4 sm:grid-cols-2">
                            <div className="space-y-1.5">
                                <Label htmlFor="agent-name" className="text-xs">
                                    {t('common.name')}
                                </Label>
                                <Input
                                    id="agent-name"
                                    maxLength={80}
                                    value={name}
                                    onChange={(e) => setName(e.target.value)}
                                    placeholder={t('projects.agents.namePlaceholder')}
                                    required
                                />
                            </div>

                            <div className="space-y-1.5">
                                <Label className="text-xs">{t('projects.agents.role')}</Label>
                                <Select value={role} onValueChange={setRole}>
                                    <SelectTrigger>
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
                            </div>
                        </div>

                        <div className="grid gap-4 sm:grid-cols-2">
                            <div className="space-y-1.5">
                                <Label htmlFor="agent-skills" className="text-xs">
                                    {t('projects.agents.skills')}
                                </Label>
                                <Input
                                    id="agent-skills"
                                    value={skills}
                                    onChange={(e) => setSkills(e.target.value)}
                                    placeholder={t('projects.agents.skillsPlaceholder')}
                                />
                            </div>

                            <div className="space-y-1.5">
                                <Label htmlFor="agent-days" className="text-xs">
                                    {t('projects.agents.days')}
                                </Label>
                                <Input
                                    id="agent-days"
                                    type="number"
                                    min={1}
                                    max={90}
                                    value={days}
                                    onChange={(e) => setDays(e.target.value)}
                                />
                                <div className="flex items-center gap-1 pt-0.5">
                                    {['7', '30', '60', '90'].map((preset) => (
                                        <button
                                            key={preset}
                                            type="button"
                                            onClick={() => setDays(preset)}
                                            className={cn(
                                                'cursor-pointer rounded border px-1.5 py-0.5 text-[10px] font-medium transition-colors',
                                                days === preset
                                                    ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                                    : 'border-[var(--border-default)] text-[var(--text-muted)] hover:bg-[var(--bg-hover)]',
                                            )}
                                        >
                                            {preset}d
                                        </button>
                                    ))}
                                </div>
                            </div>
                        </div>

                        <div className="space-y-2">
                            <div className="flex items-center justify-between gap-2">
                                <Label className="text-xs">{t('projects.agents.scopes')}</Label>
                                <div className="flex items-center gap-2">
                                    <button
                                        type="button"
                                        onClick={() => setSelected([...scopes])}
                                        className="cursor-pointer text-[11px] font-medium text-[var(--accent-fg)] hover:underline"
                                    >
                                        {t('projects.agents.selectAllScopes')}
                                    </button>
                                    <span className="text-[var(--border-strong)]">·</span>
                                    <button
                                        type="button"
                                        onClick={() => setSelected([])}
                                        className="cursor-pointer text-[11px] text-[var(--text-muted)] hover:underline"
                                    >
                                        {t('projects.agents.clearScopes')}
                                    </button>
                                </div>
                            </div>
                            <div className="grid max-h-44 grid-cols-2 gap-2 overflow-y-auto rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-3">
                                {scopes.map((scope) => (
                                    <label
                                        key={scope}
                                        className="flex cursor-pointer items-center gap-2 rounded px-1.5 py-1 text-xs hover:bg-[var(--bg-hover)]"
                                    >
                                        <Checkbox
                                            checked={selected.includes(scope)}
                                            onCheckedChange={() => toggleScope(scope)}
                                        />
                                        <span className="truncate font-mono text-[11px]">{scope}</span>
                                    </label>
                                ))}
                            </div>
                        </div>

                        <div className="flex justify-end gap-2 pt-2">
                            <Button type="button" variant="ghost" onClick={() => setCreateOpen(false)}>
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
        </ProjectLayout>
    );
}
