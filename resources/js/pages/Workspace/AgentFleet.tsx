import { Head, router } from '@inertiajs/react';
import { Bot, Cpu, Plus, Server } from 'lucide-react';
import { useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import { buildJsonHeaders } from '@/lib/http';

interface FleetPayload {
    agents_count: number;
    total_tokens_used: number;
    approval_stats: { approved: number; rejected: number };
    memory_entries_count: number;
    sessions: { id: number; issue_id: number; status: string; current_step: string | null; tokens_used: number }[];
    mcp_servers: { id: number; name: string; endpoint_url: string; require_approval: boolean; is_enabled: boolean }[];
}

export default function AgentFleet({
    organization,
    fleet,
}: {
    organization: { id: number; name: string };
    fleet: FleetPayload;
}) {
    const { t } = useTranslation();
    const [mcpName, setMcpName] = useState('');
    const [mcpUrl, setMcpUrl] = useState('');
    const [busy, setBusy] = useState(false);

    const registerMcp = async () => {
        if (!mcpName.trim() || !mcpUrl.trim()) return;
        setBusy(true);
        try {
            const res = await fetch('/admin/mcp-servers', {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify({
                    name: mcpName.trim(),
                    endpoint_url: mcpUrl.trim(),
                    require_approval: true,
                }),
            });
            if (res.ok) {
                setMcpName('');
                setMcpUrl('');
                router.reload({ only: ['fleet'] });
            }
        } finally {
            setBusy(false);
        }
    };

    return (
        <AppShell>
            <Head title={`${organization.name} · ${t('agentFleetHub.title')}`} />
            <div className="space-y-6">
                <div>
                    <h1 className="flex items-center gap-2 text-2xl font-bold tracking-tight">
                        <Bot className="h-5 w-5 text-[var(--accent-fg)]" />
                        <span>{t('agentFleetHub.title')}</span>
                    </h1>
                    <p className="text-sm text-[var(--text-muted)]">{t('agentFleetHub.subtitle')}</p>
                </div>

                <div className="grid gap-4 md:grid-cols-4">
                    <Card>
                        <CardHeader className="pb-2">
                            <CardTitle className="text-xs text-[var(--text-muted)]">
                                {t('agentFleetHub.totalTokens')}
                            </CardTitle>
                        </CardHeader>
                        <CardContent className="text-xl font-semibold">
                            {fleet.total_tokens_used.toLocaleString()}
                        </CardContent>
                    </Card>
                    <Card>
                        <CardHeader className="pb-2">
                            <CardTitle className="text-xs text-[var(--text-muted)]">
                                {t('agentFleetHub.approvalsAccepted')}
                            </CardTitle>
                        </CardHeader>
                        <CardContent className="text-xl font-semibold">{fleet.approval_stats.approved}</CardContent>
                    </Card>
                    <Card>
                        <CardHeader className="pb-2">
                            <CardTitle className="text-xs text-[var(--text-muted)]">
                                {t('agentFleetHub.approvalsRejected')}
                            </CardTitle>
                        </CardHeader>
                        <CardContent className="text-xl font-semibold">{fleet.approval_stats.rejected}</CardContent>
                    </Card>
                    <Card>
                        <CardHeader className="pb-2">
                            <CardTitle className="text-xs text-[var(--text-muted)]">
                                {t('agentFleetHub.memoryEntries')}
                            </CardTitle>
                        </CardHeader>
                        <CardContent className="text-xl font-semibold">{fleet.memory_entries_count}</CardContent>
                    </Card>
                </div>

                <div className="grid gap-6 lg:grid-cols-2">
                    <Card>
                        <CardHeader>
                            <CardTitle className="flex items-center gap-2 text-base">
                                <Cpu className="h-4 w-4" />
                                <span>{t('agentFleetHub.liveSessions')}</span>
                            </CardTitle>
                        </CardHeader>
                        <CardContent className="space-y-2">
                            {fleet.sessions.map((s) => (
                                <div
                                    key={s.id}
                                    className="flex items-center justify-between rounded-md border border-[var(--border-subtle)] px-3 py-2 text-sm"
                                >
                                    <div>
                                        <div className="font-medium">Issue #{s.issue_id}</div>
                                        <div className="text-xs text-[var(--text-muted)]">
                                            {s.current_step || s.status}
                                        </div>
                                    </div>
                                    <div className="flex items-center gap-2">
                                        <Badge variant="outline">{s.status}</Badge>
                                        <span className="text-xs text-[var(--text-muted)]">{s.tokens_used} tok</span>
                                    </div>
                                </div>
                            ))}
                        </CardContent>
                    </Card>

                    <Card>
                        <CardHeader>
                            <CardTitle className="flex items-center gap-2 text-base">
                                <Server className="h-4 w-4" />
                                <span>{t('agentFleetHub.mcpSectionTitle')}</span>
                            </CardTitle>
                        </CardHeader>
                        <CardContent className="space-y-3">
                            <div className="grid gap-2 sm:grid-cols-3">
                                <Input
                                    value={mcpName}
                                    onChange={(e) => setMcpName(e.target.value)}
                                    placeholder={t('agentFleetHub.mcpNamePlaceholder')}
                                />
                                <Input
                                    value={mcpUrl}
                                    onChange={(e) => setMcpUrl(e.target.value)}
                                    placeholder={t('agentFleetHub.mcpUrlPlaceholder')}
                                />
                                <Button disabled={busy || !mcpName.trim() || !mcpUrl.trim()} onClick={registerMcp}>
                                    <Plus className="mr-1 h-4 w-4" />
                                    {t('agentFleetHub.addMcpServer')}
                                </Button>
                            </div>
                            {fleet.mcp_servers.map((srv) => (
                                <div
                                    key={srv.id}
                                    className="flex items-center justify-between rounded-md border border-[var(--border-subtle)] px-3 py-2 text-sm"
                                >
                                    <div>
                                        <div className="font-medium">{srv.name}</div>
                                        <div className="text-xs text-[var(--text-muted)]">{srv.endpoint_url}</div>
                                    </div>
                                    <Badge variant="outline">
                                        {srv.require_approval ? 'Approval Required' : 'Direct'}
                                    </Badge>
                                </div>
                            ))}
                        </CardContent>
                    </Card>
                </div>
            </div>
        </AppShell>
    );
}
