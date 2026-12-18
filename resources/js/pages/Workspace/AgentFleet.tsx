import { Head, Link, router } from '@inertiajs/react';
import { Bot, CheckCircle2, Cpu, Pause, Play, Plus, RotateCcw, Server, Sliders } from 'lucide-react';
import { useEffect, useState } from 'react';
import { toast } from 'sonner';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';
import { OrgAdminLayout } from '@/layouts/OrgAdminLayout';
import { apiRequest } from '@/lib/http';

interface AgentSessionDto {
    id: number;
    issue_id: number;
    issue_key?: string | null;
    status: string;
    current_step: string | null;
    tokens_used: number;
}

interface McpServerDto {
    id: number;
    name: string;
    endpoint_url: string;
    auth_mode?: string;
    require_approval: boolean;
    is_enabled: boolean;
}

interface ProjectAiBudgetDto {
    id: number;
    project_id: number;
    monthly_token_limit: number;
    tokens_used: number;
    max_requests_per_hour: number;
    requests_this_hour: number;
    provider: string;
    model_name: string;
    is_enabled: boolean;
}

interface FleetProjectDto {
    id: number;
    key: string;
    name: string;
}

interface FleetPayload {
    agents_count: number;
    total_tokens_used: number;
    approval_stats: { approved: number; rejected: number };
    memory_entries_count: number;
    sessions: AgentSessionDto[];
    mcp_servers: McpServerDto[];
    ai_budgets?: ProjectAiBudgetDto[];
    projects?: FleetProjectDto[];
}

interface BudgetDraft {
    monthly_token_limit: string;
    provider: string;
    model_name: string;
    is_enabled: boolean;
}

const AUTH_MODES = ['none', 'bearer', 'header'] as const;
const AI_PROVIDERS = ['ollama', 'openai', 'gemini', 'local'] as const;

function buildBudgetDrafts(projects: FleetProjectDto[], budgets: ProjectAiBudgetDto[]): Record<number, BudgetDraft> {
    const map: Record<number, BudgetDraft> = {};
    for (const project of projects) {
        const existing = budgets.find((b) => b.project_id === project.id);
        map[project.id] = {
            monthly_token_limit: String(existing?.monthly_token_limit ?? 500000),
            provider: existing?.provider || 'ollama',
            model_name: existing?.model_name || 'llama3.2',
            is_enabled: existing ? existing.is_enabled : true,
        };
    }
    return map;
}

export default function AgentFleet({
    organization,
    fleet,
}: {
    organization: { id: number; name: string };
    fleet: FleetPayload;
}) {
    const { t } = useTranslation();
    const projects = fleet.projects ?? [];
    const budgets = fleet.ai_budgets ?? [];

    const [mcpName, setMcpName] = useState('');
    const [mcpUrl, setMcpUrl] = useState('');
    const [mcpAuthMode, setMcpAuthMode] = useState<string>('none');
    const [mcpRequireApproval, setMcpRequireApproval] = useState(true);
    const [mcpError, setMcpError] = useState<string | null>(null);
    const [mcpBusy, setMcpBusy] = useState(false);

    const [sessionBusyId, setSessionBusyId] = useState<number | null>(null);
    const [budgetBusyId, setBudgetBusyId] = useState<number | null>(null);
    const [budgetDrafts, setBudgetDrafts] = useState<Record<number, BudgetDraft>>(() =>
        buildBudgetDrafts(projects, budgets),
    );

    useEffect(() => {
        setBudgetDrafts(buildBudgetDrafts(fleet.projects ?? [], fleet.ai_budgets ?? []));
    }, [fleet.projects, fleet.ai_budgets]);

    const registerMcp = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!mcpName.trim() || !mcpUrl.trim()) return;
        setMcpBusy(true);
        setMcpError(null);
        try {
            const res = await apiRequest('/admin/mcp-servers', {
                method: 'POST',
                fallbackError: t('errors.serverErrorTitle'),
                body: {
                    name: mcpName.trim(),
                    endpoint_url: mcpUrl.trim(),
                    auth_mode: mcpAuthMode,
                    require_approval: mcpRequireApproval,
                },
            });
            if (!res.ok) {
                const msg = res.error ?? t('errors.serverErrorTitle');
                setMcpError(msg);
                toast.error(msg);
                return;
            }
            setMcpName('');
            setMcpUrl('');
            setMcpAuthMode('none');
            setMcpRequireApproval(true);
            toast.success(t('agentFleetHub.mcpRegisteredToast'));
            router.reload({ only: ['fleet'] });
        } finally {
            setMcpBusy(false);
        }
    };

    const updateSessionStatus = async (session: AgentSessionDto, status: string) => {
        setSessionBusyId(session.id);
        try {
            const res = await apiRequest(`/agent-sessions/${session.id}`, {
                method: 'PATCH',
                fallbackError: t('errors.serverErrorTitle'),
                body: {
                    status,
                    current_step: session.current_step,
                },
            });
            if (!res.ok) {
                toast.error(res.error ?? t('errors.serverErrorTitle'));
                return;
            }
            toast.success(t('agentFleetHub.sessionUpdatedToast'));
            router.reload({ only: ['fleet'] });
        } finally {
            setSessionBusyId(null);
        }
    };

    const updateDraft = (projectId: number, patch: Partial<BudgetDraft>) => {
        setBudgetDrafts((prev) => ({
            ...prev,
            [projectId]: {
                ...(prev[projectId] ?? {
                    monthly_token_limit: '500000',
                    provider: 'ollama',
                    model_name: 'llama3.2',
                    is_enabled: true,
                }),
                ...patch,
            },
        }));
    };

    const saveProjectBudget = async (projectId: number) => {
        const draft = budgetDrafts[projectId];
        if (!draft) return;
        const existing = budgets.find((b) => b.project_id === projectId);
        const parsedLimit = Number.parseInt(draft.monthly_token_limit, 10);
        setBudgetBusyId(projectId);
        try {
            const res = await apiRequest(`/projects/${projectId}/ai/budget`, {
                method: 'PUT',
                fallbackError: t('errors.serverErrorTitle'),
                body: {
                    monthly_token_limit: Number.isNaN(parsedLimit) ? 0 : Math.max(0, parsedLimit),
                    max_requests_per_hour: existing?.max_requests_per_hour ?? 100,
                    provider: draft.provider,
                    model_name: draft.model_name.trim() || 'llama3.2',
                    is_enabled: draft.is_enabled,
                },
            });
            if (!res.ok) {
                toast.error(res.error ?? t('errors.serverErrorTitle'));
                return;
            }
            toast.success(t('agentFleetHub.budgetUpdatedToast'));
            router.reload({ only: ['fleet'] });
        } finally {
            setBudgetBusyId(null);
        }
    };

    return (
        <OrgAdminLayout maxWidth="max-w-5xl">
            <Head title={`${organization.name} · ${t('agentFleetHub.title')}`} />
            <div className="space-y-6">
                <div>
                    <h1 className="flex items-center gap-2 text-2xl font-bold tracking-tight text-[var(--text-primary)]">
                        <Bot className="h-5 w-5 text-[var(--accent-fg)]" />
                        <span>{t('agentFleetHub.title')}</span>
                    </h1>
                    <p className="text-sm text-[var(--text-muted)]">{t('agentFleetHub.subtitle')}</p>
                </div>

                {/* KPI Strip */}
                <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-5">
                    <Card>
                        <CardHeader className="pb-2">
                            <CardTitle className="text-xs text-[var(--text-muted)]">
                                {t('agentFleetHub.activeAgentsCount')}
                            </CardTitle>
                        </CardHeader>
                        <CardContent className="text-xl font-semibold text-[var(--text-primary)]">
                            {fleet.agents_count}
                        </CardContent>
                    </Card>
                    <Card>
                        <CardHeader className="pb-2">
                            <CardTitle className="text-xs text-[var(--text-muted)]">
                                {t('agentFleetHub.totalTokens')}
                            </CardTitle>
                        </CardHeader>
                        <CardContent className="text-xl font-semibold text-[var(--text-primary)]">
                            {fleet.total_tokens_used.toLocaleString()}
                        </CardContent>
                    </Card>
                    <Card>
                        <CardHeader className="pb-2">
                            <CardTitle className="text-xs text-[var(--text-muted)]">
                                {t('agentFleetHub.approvalsAccepted')}
                            </CardTitle>
                        </CardHeader>
                        <CardContent className="text-xl font-semibold text-[var(--text-primary)]">
                            {fleet.approval_stats.approved}
                        </CardContent>
                    </Card>
                    <Card>
                        <CardHeader className="pb-2">
                            <CardTitle className="text-xs text-[var(--text-muted)]">
                                {t('agentFleetHub.approvalsRejected')}
                            </CardTitle>
                        </CardHeader>
                        <CardContent className="text-xl font-semibold text-[var(--text-primary)]">
                            {fleet.approval_stats.rejected}
                        </CardContent>
                    </Card>
                    <Card>
                        <CardHeader className="pb-2">
                            <CardTitle className="text-xs text-[var(--text-muted)]">
                                {t('agentFleetHub.memoryEntries')}
                            </CardTitle>
                        </CardHeader>
                        <CardContent className="text-xl font-semibold text-[var(--text-primary)]">
                            {fleet.memory_entries_count}
                        </CardContent>
                    </Card>
                </div>

                <div className="grid gap-6 lg:grid-cols-2">
                    {/* Recent Agent Sessions */}
                    <Card>
                        <CardHeader>
                            <CardTitle className="flex items-center gap-2 text-base">
                                <Cpu className="h-4 w-4 text-[var(--accent-fg)]" />
                                <span>{t('agentFleetHub.liveSessions')}</span>
                            </CardTitle>
                        </CardHeader>
                        <CardContent className="space-y-2.5">
                            {fleet.sessions.length === 0 ? (
                                <p className="rounded-md border border-dashed border-[var(--border-subtle)] py-6 text-center text-xs text-[var(--text-muted)]">
                                    {t('agentFleetHub.emptySessions')}
                                </p>
                            ) : (
                                fleet.sessions.map((s) => {
                                    const isTerminal = s.status === 'completed' || s.status === 'rolled_back';
                                    const isPaused = s.status === 'paused';
                                    return (
                                        <div
                                            key={s.id}
                                            className="space-y-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)] p-3 text-sm"
                                        >
                                            <div className="flex flex-wrap items-center justify-between gap-2">
                                                <div>
                                                    {s.issue_key ? (
                                                        <Link
                                                            href={`/browse/${s.issue_key}`}
                                                            className="font-medium text-[var(--accent-fg)] hover:underline"
                                                        >
                                                            {s.issue_key}
                                                        </Link>
                                                    ) : (
                                                        <div className="font-medium text-[var(--text-primary)]">
                                                            {t('agentFleetHub.issueLabel')} #{s.issue_id}
                                                        </div>
                                                    )}
                                                    <div className="text-xs text-[var(--text-muted)]">
                                                        {s.current_step || s.status}
                                                    </div>
                                                </div>
                                                <div className="flex items-center gap-2">
                                                    <Badge variant="outline">{s.status}</Badge>
                                                    <span className="text-xs text-[var(--text-muted)]">
                                                        {s.tokens_used} {t('agentFleetHub.tokensShort')}
                                                    </span>
                                                </div>
                                            </div>
                                            {!isTerminal && (
                                                <div className="flex flex-wrap items-center gap-1.5 pt-1">
                                                    {isPaused ? (
                                                        <Button
                                                            type="button"
                                                            size="sm"
                                                            variant="outline"
                                                            className="h-7 gap-1 text-xs"
                                                            disabled={sessionBusyId === s.id}
                                                            onClick={() => void updateSessionStatus(s, 'thinking')}
                                                        >
                                                            <Play className="h-3 w-3" />
                                                            <span>{t('agentFleetHub.resumeSession')}</span>
                                                        </Button>
                                                    ) : (
                                                        <Button
                                                            type="button"
                                                            size="sm"
                                                            variant="outline"
                                                            className="h-7 gap-1 text-xs"
                                                            disabled={sessionBusyId === s.id}
                                                            onClick={() => void updateSessionStatus(s, 'paused')}
                                                        >
                                                            <Pause className="h-3 w-3" />
                                                            <span>{t('agentFleetHub.pauseSession')}</span>
                                                        </Button>
                                                    )}
                                                    <Button
                                                        type="button"
                                                        size="sm"
                                                        variant="outline"
                                                        className="h-7 gap-1 text-xs"
                                                        disabled={sessionBusyId === s.id}
                                                        onClick={() => void updateSessionStatus(s, 'completed')}
                                                    >
                                                        <CheckCircle2 className="h-3 w-3" />
                                                        <span>{t('agentFleetHub.completeSession')}</span>
                                                    </Button>
                                                    <Button
                                                        type="button"
                                                        size="sm"
                                                        variant="outline"
                                                        className="h-7 gap-1 text-xs text-[var(--danger-fg)]"
                                                        disabled={sessionBusyId === s.id}
                                                        onClick={() => void updateSessionStatus(s, 'rolled_back')}
                                                    >
                                                        <RotateCcw className="h-3 w-3" />
                                                        <span>{t('agentFleetHub.rollbackSession')}</span>
                                                    </Button>
                                                </div>
                                            )}
                                        </div>
                                    );
                                })
                            )}
                        </CardContent>
                    </Card>

                    {/* External MCP Servers */}
                    <Card>
                        <CardHeader>
                            <CardTitle className="flex items-center gap-2 text-base">
                                <Server className="h-4 w-4 text-[var(--accent-fg)]" />
                                <span>{t('agentFleetHub.mcpSectionTitle')}</span>
                            </CardTitle>
                        </CardHeader>
                        <CardContent className="space-y-4">
                            <form onSubmit={(e) => void registerMcp(e)} className="space-y-3">
                                <div className="grid gap-2 sm:grid-cols-2">
                                    <Input
                                        value={mcpName}
                                        onChange={(e) => setMcpName(e.target.value)}
                                        placeholder={t('agentFleetHub.mcpNamePlaceholder')}
                                        required
                                    />
                                    <Input
                                        value={mcpUrl}
                                        onChange={(e) => {
                                            setMcpUrl(e.target.value);
                                            if (mcpError) setMcpError(null);
                                        }}
                                        placeholder={t('agentFleetHub.mcpUrlPlaceholder')}
                                        required
                                    />
                                </div>
                                <div className="flex flex-wrap items-center justify-between gap-3">
                                    <div className="flex items-center gap-2">
                                        <Label className="text-xs text-[var(--text-secondary)]">
                                            {t('agentFleetHub.authModeLabel')}
                                        </Label>
                                        <Select value={mcpAuthMode} onValueChange={setMcpAuthMode}>
                                            <SelectTrigger className="h-8 w-32">
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                {AUTH_MODES.map((mode) => (
                                                    <SelectItem key={mode} value={mode}>
                                                        {mode}
                                                    </SelectItem>
                                                ))}
                                            </SelectContent>
                                        </Select>
                                    </div>
                                    <div className="flex items-center gap-2">
                                        <Switch
                                            id="mcp-require-approval"
                                            checked={mcpRequireApproval}
                                            onCheckedChange={setMcpRequireApproval}
                                        />
                                        <Label htmlFor="mcp-require-approval" className="cursor-pointer text-xs">
                                            {t('agentFleetHub.requireApprovalLabel')}
                                        </Label>
                                    </div>
                                    <Button
                                        type="submit"
                                        size="sm"
                                        disabled={mcpBusy || !mcpName.trim() || !mcpUrl.trim()}
                                    >
                                        <Plus className="h-4 w-4" />
                                        <span>{t('agentFleetHub.addMcpServer')}</span>
                                    </Button>
                                </div>
                                {mcpError && (
                                    <p className="rounded-md border border-[var(--danger-fg)]/30 bg-[var(--danger-bg)] px-2.5 py-1.5 text-xs text-[var(--danger-fg)]">
                                        {mcpError}
                                    </p>
                                )}
                            </form>

                            {fleet.mcp_servers.length === 0 ? (
                                <p className="rounded-md border border-dashed border-[var(--border-subtle)] py-6 text-center text-xs text-[var(--text-muted)]">
                                    {t('agentFleetHub.emptyMcp')}
                                </p>
                            ) : (
                                <div className="space-y-2">
                                    {fleet.mcp_servers.map((srv) => (
                                        <div
                                            key={srv.id}
                                            className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)] px-3 py-2 text-sm"
                                        >
                                            <div className="min-w-0">
                                                <div className="font-medium text-[var(--text-primary)]">{srv.name}</div>
                                                <div className="truncate font-mono text-xs text-[var(--text-muted)]">
                                                    {srv.endpoint_url}
                                                </div>
                                            </div>
                                            <div className="flex items-center gap-1.5">
                                                {srv.auth_mode && <Badge variant="default">{srv.auth_mode}</Badge>}
                                                <Badge variant="outline">
                                                    {srv.require_approval
                                                        ? t('agentFleetHub.approvalRequired')
                                                        : t('agentFleetHub.directMode')}
                                                </Badge>
                                            </div>
                                        </div>
                                    ))}
                                </div>
                            )}
                        </CardContent>
                    </Card>
                </div>

                {/* Project AI Budgets */}
                <Card>
                    <CardHeader>
                        <CardTitle className="flex items-center gap-2 text-base">
                            <Sliders className="h-4 w-4 text-[var(--accent-fg)]" />
                            <span>{t('agentFleetHub.aiBudgetsTitle')}</span>
                        </CardTitle>
                    </CardHeader>
                    <CardContent className="space-y-3">
                        {projects.length === 0 ? (
                            <p className="rounded-md border border-dashed border-[var(--border-subtle)] py-6 text-center text-xs text-[var(--text-muted)]">
                                {t('agentFleetHub.emptyBudgets')}
                            </p>
                        ) : (
                            projects.map((project) => {
                                const existing = budgets.find((b) => b.project_id === project.id);
                                const draft = budgetDrafts[project.id] ?? {
                                    monthly_token_limit: '500000',
                                    provider: 'ollama',
                                    model_name: 'llama3.2',
                                    is_enabled: true,
                                };
                                return (
                                    <div
                                        key={project.id}
                                        className="grid gap-3 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)] p-3.5 md:grid-cols-12 md:items-end"
                                    >
                                        <div className="md:col-span-3">
                                            <div className="text-xs text-[var(--text-muted)]">{project.key}</div>
                                            <div className="font-medium text-sm text-[var(--text-primary)]">
                                                {project.name}
                                            </div>
                                            {existing && (
                                                <div className="text-[11px] text-[var(--text-muted)]">
                                                    {existing.tokens_used.toLocaleString()}{' '}
                                                    {t('agentFleetHub.tokensShort')}
                                                </div>
                                            )}
                                        </div>
                                        <div className="space-y-1 md:col-span-2">
                                            <Label className="text-xs">{t('agentFleetHub.monthlyLimitLabel')}</Label>
                                            <Input
                                                type="number"
                                                min={0}
                                                value={draft.monthly_token_limit}
                                                onChange={(e) =>
                                                    updateDraft(project.id, { monthly_token_limit: e.target.value })
                                                }
                                            />
                                        </div>
                                        <div className="space-y-1 md:col-span-2">
                                            <Label className="text-xs">{t('aiSettings.providerLabel')}</Label>
                                            <Select
                                                value={draft.provider}
                                                onValueChange={(val) => updateDraft(project.id, { provider: val })}
                                            >
                                                <SelectTrigger>
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    {AI_PROVIDERS.map((prov) => (
                                                        <SelectItem key={prov} value={prov}>
                                                            {prov}
                                                        </SelectItem>
                                                    ))}
                                                </SelectContent>
                                            </Select>
                                        </div>
                                        <div className="space-y-1 md:col-span-2">
                                            <Label className="text-xs">{t('aiSettings.chatModelLabel')}</Label>
                                            <Input
                                                value={draft.model_name}
                                                onChange={(e) =>
                                                    updateDraft(project.id, { model_name: e.target.value })
                                                }
                                            />
                                        </div>
                                        <div className="flex items-center gap-2 pb-1.5 md:col-span-1">
                                            <Switch
                                                checked={draft.is_enabled}
                                                onCheckedChange={(checked) =>
                                                    updateDraft(project.id, { is_enabled: checked })
                                                }
                                                aria-label={
                                                    draft.is_enabled ? t('common.enabled') : t('common.disabled')
                                                }
                                            />
                                        </div>
                                        <div className="flex justify-end md:col-span-2">
                                            <Button
                                                type="button"
                                                size="sm"
                                                className="w-full md:w-auto"
                                                disabled={budgetBusyId === project.id}
                                                onClick={() => void saveProjectBudget(project.id)}
                                            >
                                                {budgetBusyId === project.id
                                                    ? t('common.saving')
                                                    : t('agentFleetHub.saveBudget')}
                                            </Button>
                                        </div>
                                    </div>
                                );
                            })
                        )}
                    </CardContent>
                </Card>
            </div>
        </OrgAdminLayout>
    );
}
