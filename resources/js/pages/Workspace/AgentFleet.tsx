import { Head, Link, router } from '@inertiajs/react';
import { Bot, CheckCircle2, Cpu, Pause, Play, Plus, RotateCcw, Server } from 'lucide-react';
import { useEffect, useId, useState } from 'react';
import { toast } from 'sonner';
import { StatTile } from '@/components/admin/StatTile';
import {
    SettingsCard,
    SettingsColumns,
    SettingsEmpty,
    SettingsField,
    SettingsNote,
    SettingsPageHeader,
    SettingsRow,
    SettingsRows,
} from '@/components/settings/SettingsPrimitives';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { type TranslationKey, useTranslation } from '@/i18n';
import { OrgAdminLayout } from '@/layouts/OrgAdminLayout';
import { apiRequest } from '@/lib/http';
import { cn } from '@/lib/utils';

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
const AI_PROVIDER_NAMES: Record<string, string> = { ollama: 'Ollama', openai: 'OpenAI', gemini: 'Gemini' };

const BUDGET_COLUMNS = 'xl:grid xl:grid-cols-[minmax(0,1fr)_9rem_8rem_10rem_3.5rem_7rem] xl:items-center xl:gap-4';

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
    const { t, locale } = useTranslation();
    const id = useId();
    const projects = fleet.projects ?? [];
    const budgets = fleet.ai_budgets ?? [];

    const [mcpOpen, setMcpOpen] = useState(false);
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
            setMcpOpen(false);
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

    const translated = (group: 'sessionStatus' | 'authModes', value: string) => {
        const key = `agentFleetHub.${group}.${value}`;
        const label = t(key as TranslationKey);
        return label === key ? value : label;
    };

    return (
        <OrgAdminLayout>
            <Head title={`${organization.name} · ${t('agentFleetHub.title')}`} />
            <SettingsPageHeader icon={Bot} title={t('agentFleetHub.title')} subtitle={t('agentFleetHub.subtitle')} />
            <div className="space-y-6">
                <div className="grid grid-cols-2 gap-4 sm:grid-cols-3 lg:grid-cols-5">
                    <StatTile label={t('agentFleetHub.activeAgentsCount')} value={fleet.agents_count} />
                    <StatTile
                        label={t('agentFleetHub.totalTokens')}
                        value={fleet.total_tokens_used.toLocaleString(locale)}
                    />
                    <StatTile label={t('agentFleetHub.approvalsAccepted')} value={fleet.approval_stats.approved} />
                    <StatTile label={t('agentFleetHub.approvalsRejected')} value={fleet.approval_stats.rejected} />
                    <StatTile label={t('agentFleetHub.memoryEntries')} value={fleet.memory_entries_count} />
                </div>

                <SettingsCard title={t('agentFleetHub.liveSessions')} count={fleet.sessions.length}>
                    {fleet.sessions.length === 0 ? (
                        <SettingsEmpty>{t('agentFleetHub.emptySessions')}</SettingsEmpty>
                    ) : (
                        <SettingsRows>
                            {fleet.sessions.map((s) => {
                                const isTerminal = s.status === 'completed' || s.status === 'rolled_back';
                                const isPaused = s.status === 'paused';
                                return (
                                    <SettingsRow
                                        key={s.id}
                                        icon={Cpu}
                                        title={
                                            s.issue_key ? (
                                                <Link
                                                    href={`/browse/${s.issue_key}`}
                                                    className="text-[var(--accent-fg)] hover:underline"
                                                >
                                                    {s.issue_key}
                                                </Link>
                                            ) : (
                                                `${t('agentFleetHub.issueLabel')} #${s.issue_id}`
                                            )
                                        }
                                        meta={
                                            <Badge variant={s.status === 'waiting_approval' ? 'warning' : 'default'}>
                                                {translated('sessionStatus', s.status)}
                                            </Badge>
                                        }
                                        description={
                                            <span className="flex flex-wrap gap-x-3">
                                                {s.current_step && s.current_step !== s.status && (
                                                    <span className="min-w-0 wrap-anywhere">
                                                        {translated('sessionStatus', s.current_step)}
                                                    </span>
                                                )}
                                                <span className="tabular-nums">
                                                    {s.tokens_used.toLocaleString(locale)}{' '}
                                                    {t('agentFleetHub.tokensShort')}
                                                </span>
                                            </span>
                                        }
                                        actions={
                                            !isTerminal && (
                                                <>
                                                    {isPaused ? (
                                                        <Button
                                                            type="button"
                                                            size="sm"
                                                            variant="outline"
                                                            disabled={sessionBusyId === s.id}
                                                            onClick={() => void updateSessionStatus(s, 'thinking')}
                                                        >
                                                            <Play className="h-3.5 w-3.5" />
                                                            <span>{t('agentFleetHub.resumeSession')}</span>
                                                        </Button>
                                                    ) : (
                                                        <Button
                                                            type="button"
                                                            size="sm"
                                                            variant="outline"
                                                            disabled={sessionBusyId === s.id}
                                                            onClick={() => void updateSessionStatus(s, 'paused')}
                                                        >
                                                            <Pause className="h-3.5 w-3.5" />
                                                            <span>{t('agentFleetHub.pauseSession')}</span>
                                                        </Button>
                                                    )}
                                                    <Button
                                                        type="button"
                                                        size="sm"
                                                        variant="outline"
                                                        disabled={sessionBusyId === s.id}
                                                        onClick={() => void updateSessionStatus(s, 'completed')}
                                                    >
                                                        <CheckCircle2 className="h-3.5 w-3.5" />
                                                        <span>{t('agentFleetHub.completeSession')}</span>
                                                    </Button>
                                                    <Button
                                                        type="button"
                                                        size="sm"
                                                        variant="outline"
                                                        className="text-[var(--danger-fg)]"
                                                        disabled={sessionBusyId === s.id}
                                                        onClick={() => void updateSessionStatus(s, 'rolled_back')}
                                                    >
                                                        <RotateCcw className="h-3.5 w-3.5" />
                                                        <span>{t('agentFleetHub.rollbackSession')}</span>
                                                    </Button>
                                                </>
                                            )
                                        }
                                    />
                                );
                            })}
                        </SettingsRows>
                    )}
                </SettingsCard>

                <SettingsCard
                    title={t('agentFleetHub.mcpSectionTitle')}
                    count={fleet.mcp_servers.length}
                    action={
                        <Button type="button" size="sm" onClick={() => setMcpOpen(true)}>
                            <Plus className="h-4 w-4" />
                            <span>{t('agentFleetHub.addMcpServer')}</span>
                        </Button>
                    }
                >
                    {fleet.mcp_servers.length === 0 ? (
                        <SettingsEmpty>{t('agentFleetHub.emptyMcp')}</SettingsEmpty>
                    ) : (
                        <SettingsRows>
                            {fleet.mcp_servers.map((srv) => (
                                <SettingsRow
                                    key={srv.id}
                                    icon={Server}
                                    title={srv.name}
                                    description={<span className="font-mono break-all">{srv.endpoint_url}</span>}
                                    actions={
                                        <span className="text-xs text-[var(--text-secondary)]">
                                            {srv.auth_mode && `${translated('authModes', srv.auth_mode)} · `}
                                            {srv.require_approval
                                                ? t('agentFleetHub.approvalRequired')
                                                : t('agentFleetHub.directMode')}
                                        </span>
                                    }
                                />
                            ))}
                        </SettingsRows>
                    )}
                </SettingsCard>

                <SettingsCard title={t('agentFleetHub.aiBudgetsTitle')} count={projects.length}>
                    {projects.length === 0 ? (
                        <SettingsEmpty>{t('agentFleetHub.emptyBudgets')}</SettingsEmpty>
                    ) : (
                        <>
                            <SettingsColumns className={BUDGET_COLUMNS}>
                                <span>{t('agentFleetHub.projectLabel')}</span>
                                <span>{t('agentFleetHub.monthlyLimitLabel')}</span>
                                <span>{t('aiSettings.providerLabel')}</span>
                                <span>{t('aiSettings.chatModelLabel')}</span>
                                <span>{t('common.enabled')}</span>
                                <span />
                            </SettingsColumns>
                            <SettingsRows>
                                {projects.map((project) => {
                                    const existing = budgets.find((b) => b.project_id === project.id);
                                    const draft = budgetDrafts[project.id] ?? {
                                        monthly_token_limit: '500000',
                                        provider: 'ollama',
                                        model_name: 'llama3.2',
                                        is_enabled: true,
                                    };
                                    // A project without a budget can save the defaults as its first one.
                                    const canSave =
                                        !existing ||
                                        draft.monthly_token_limit !== String(existing.monthly_token_limit) ||
                                        draft.provider !== existing.provider ||
                                        draft.model_name !== existing.model_name ||
                                        draft.is_enabled !== existing.is_enabled;
                                    const fieldId = `${id}-budget-${project.id}`;
                                    return (
                                        <li
                                            key={project.id}
                                            className={cn(
                                                'grid gap-3 px-5 py-3.5 transition-colors hover:bg-[var(--bg-surface)] sm:grid-cols-3',
                                                BUDGET_COLUMNS,
                                            )}
                                        >
                                            <div className="min-w-0 sm:col-span-3 xl:col-span-1">
                                                <div className="text-sm font-medium wrap-anywhere text-[var(--text-primary)]">
                                                    {project.name}
                                                </div>
                                                <div className="text-xs text-[var(--text-muted)]">
                                                    {project.key}
                                                    {existing &&
                                                        ` · ${existing.tokens_used.toLocaleString(locale)} ${t('agentFleetHub.tokensShort')}`}
                                                </div>
                                            </div>
                                            <div className="min-w-0 space-y-1.5 xl:space-y-0">
                                                <Label htmlFor={`${fieldId}-limit`} className="xl:sr-only">
                                                    {t('agentFleetHub.monthlyLimitLabel')}
                                                </Label>
                                                <Input
                                                    id={`${fieldId}-limit`}
                                                    type="number"
                                                    min={0}
                                                    value={draft.monthly_token_limit}
                                                    onChange={(e) =>
                                                        updateDraft(project.id, { monthly_token_limit: e.target.value })
                                                    }
                                                />
                                            </div>
                                            <div className="min-w-0 space-y-1.5 xl:space-y-0">
                                                <Label htmlFor={`${fieldId}-provider`} className="xl:sr-only">
                                                    {t('aiSettings.providerLabel')}
                                                </Label>
                                                <Select
                                                    value={draft.provider}
                                                    onValueChange={(val) => updateDraft(project.id, { provider: val })}
                                                >
                                                    <SelectTrigger id={`${fieldId}-provider`}>
                                                        <SelectValue />
                                                    </SelectTrigger>
                                                    <SelectContent>
                                                        {AI_PROVIDERS.map((prov) => (
                                                            <SelectItem key={prov} value={prov}>
                                                                {AI_PROVIDER_NAMES[prov] ??
                                                                    t('agentFleetHub.providerLocal')}
                                                            </SelectItem>
                                                        ))}
                                                    </SelectContent>
                                                </Select>
                                            </div>
                                            <div className="min-w-0 space-y-1.5 xl:space-y-0">
                                                <Label htmlFor={`${fieldId}-model`} className="xl:sr-only">
                                                    {t('aiSettings.chatModelLabel')}
                                                </Label>
                                                <Input
                                                    id={`${fieldId}-model`}
                                                    value={draft.model_name}
                                                    onChange={(e) =>
                                                        updateDraft(project.id, { model_name: e.target.value })
                                                    }
                                                />
                                            </div>
                                            <label className="flex cursor-pointer items-center justify-between gap-3 text-xs text-[var(--text-secondary)] sm:justify-start">
                                                <span className="xl:sr-only">{t('common.enabled')}</span>
                                                <Switch
                                                    checked={draft.is_enabled}
                                                    onCheckedChange={(checked) =>
                                                        updateDraft(project.id, { is_enabled: checked })
                                                    }
                                                    aria-label={`${draft.is_enabled ? t('common.enabled') : t('common.disabled')}: ${project.name}`}
                                                />
                                            </label>
                                            <div className="flex justify-end sm:col-span-2 xl:col-span-1">
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant="outline"
                                                    className="w-full sm:w-auto"
                                                    disabled={!canSave || budgetBusyId === project.id}
                                                    onClick={() => void saveProjectBudget(project.id)}
                                                >
                                                    {budgetBusyId === project.id
                                                        ? t('common.saving')
                                                        : t('agentFleetHub.saveBudget')}
                                                </Button>
                                            </div>
                                        </li>
                                    );
                                })}
                            </SettingsRows>
                        </>
                    )}
                </SettingsCard>
            </div>

            <Dialog open={mcpOpen} onOpenChange={setMcpOpen}>
                <DialogContent
                    header={
                        <DialogHeader>
                            <DialogTitle>{t('agentFleetHub.addMcpServer')}</DialogTitle>
                            <DialogDescription>{t('agentFleetHub.mcpSectionTitle')}</DialogDescription>
                        </DialogHeader>
                    }
                >
                    <form onSubmit={(e) => void registerMcp(e)} className="space-y-4">
                        <div className="grid gap-4 sm:grid-cols-2">
                            <SettingsField id={`${id}-mcp-name`} label={t('common.name')}>
                                <Input
                                    id={`${id}-mcp-name`}
                                    value={mcpName}
                                    onChange={(e) => setMcpName(e.target.value)}
                                    placeholder={t('agentFleetHub.mcpNamePlaceholder')}
                                    required
                                />
                            </SettingsField>
                            <SettingsField id={`${id}-mcp-auth`} label={t('agentFleetHub.authModeLabel')}>
                                <Select value={mcpAuthMode} onValueChange={setMcpAuthMode}>
                                    <SelectTrigger id={`${id}-mcp-auth`}>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {AUTH_MODES.map((mode) => (
                                            <SelectItem key={mode} value={mode}>
                                                {translated('authModes', mode)}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </SettingsField>
                        </div>
                        <SettingsField id={`${id}-mcp-url`} label="URL">
                            <Input
                                id={`${id}-mcp-url`}
                                value={mcpUrl}
                                onChange={(e) => {
                                    setMcpUrl(e.target.value);
                                    if (mcpError) setMcpError(null);
                                }}
                                placeholder={t('agentFleetHub.mcpUrlPlaceholder')}
                                className="font-mono"
                                required
                            />
                        </SettingsField>
                        <div className="flex min-h-9 items-center justify-between gap-4">
                            <Label
                                htmlFor="mcp-require-approval"
                                className="cursor-pointer text-sm font-medium tracking-normal text-[var(--text-primary)]"
                            >
                                {t('agentFleetHub.requireApprovalLabel')}
                            </Label>
                            <Switch
                                id="mcp-require-approval"
                                checked={mcpRequireApproval}
                                onCheckedChange={setMcpRequireApproval}
                            />
                        </div>
                        {mcpError && (
                            <SettingsNote tone="danger" role="alert">
                                {mcpError}
                            </SettingsNote>
                        )}
                        <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                            <Button type="button" variant="outline" onClick={() => setMcpOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={mcpBusy || !mcpName.trim() || !mcpUrl.trim()}>
                                {t('agentFleetHub.addMcpServer')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>
        </OrgAdminLayout>
    );
}
