import { CheckCircle2, KeyRound, Loader2, ShieldAlert, Sparkles, Wifi } from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { buildJsonHeaders } from '@/lib/http';

export type AiProviderType = 'openai' | 'anthropic' | 'ollama' | 'vllm' | 'openai_compatible';

export interface AiProviderConfigSummary {
    scope: 'system' | 'organization' | (string & {});
    organization_id?: number | null;
    enabled: boolean;
    provider: AiProviderType | (string & {});
    base_url: string | null;
    chat_model: string | null;
    embedding_model: string | null;
    has_api_key: boolean;
    allow_local_endpoint: boolean;
    ssrf_allowlist: string[];
    updated_at?: string | null;
}

export interface AiConnectionTestResult {
    ok: boolean;
    latency_ms: number;
    chat_ok: boolean;
    embedding_ok: boolean | null;
    message: string;
}

const DEFAULT_URLS: Record<AiProviderType, string> = {
    openai: 'https://api.openai.com/v1',
    anthropic: 'https://api.anthropic.com/v1',
    ollama: 'http://127.0.0.1:11434',
    vllm: 'http://127.0.0.1:8000/v1',
    openai_compatible: 'http://127.0.0.1:8000/v1',
};

export function AiProviderSettingsCard({
    scope,
    initialConfig,
    endpointBase,
    canManage = true,
}: {
    scope: 'system' | 'organization';
    initialConfig: AiProviderConfigSummary;
    endpointBase: string;
    canManage?: boolean;
}) {
    const { t } = useTranslation();
    const [config, setConfig] = useState<AiProviderConfigSummary>(initialConfig);
    const [enabled, setEnabled] = useState(initialConfig.enabled);
    const [provider, setProvider] = useState<AiProviderType>((initialConfig.provider as AiProviderType) || 'openai');
    const [baseUrl, setBaseUrl] = useState(initialConfig.base_url ?? '');
    const [chatModel, setChatModel] = useState(initialConfig.chat_model ?? '');
    const [embeddingModel, setEmbeddingModel] = useState(initialConfig.embedding_model ?? '');
    const [apiKey, setApiKey] = useState('');
    const [clearApiKey, setClearApiKey] = useState(false);
    const [allowLocalEndpoint, setAllowLocalEndpoint] = useState(initialConfig.allow_local_endpoint);
    const [allowlistText, setAllowlistText] = useState((initialConfig.ssrf_allowlist ?? []).join('\n'));
    const [saving, setSaving] = useState(false);
    const [testing, setTesting] = useState(false);
    const [testResult, setTestResult] = useState<AiConnectionTestResult | null>(null);
    const [errorMessage, setErrorMessage] = useState<string | null>(null);

    const isLocalCapable = provider === 'ollama' || provider === 'vllm' || provider === 'openai_compatible';

    const handleProviderChange = (next: AiProviderType) => {
        setProvider(next);
        if (next === 'openai' || next === 'anthropic') {
            setAllowLocalEndpoint(false);
        }
        setTestResult(null);
    };

    const handleSave = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!canManage || saving) return;
        setSaving(true);
        setErrorMessage(null);
        setTestResult(null);

        const ssrfAllowlist = allowlistText
            .split(/[\n,]+/)
            .map((s) => s.trim())
            .filter(Boolean);

        try {
            const res = await fetch(endpointBase, {
                method: 'PATCH',
                credentials: 'same-origin',
                headers: buildJsonHeaders(),
                body: JSON.stringify({
                    enabled,
                    provider,
                    base_url: baseUrl.trim() || null,
                    chat_model: chatModel.trim() || null,
                    embedding_model: embeddingModel.trim() || null,
                    ...(apiKey.trim() ? { api_key: apiKey.trim() } : {}),
                    clear_api_key: clearApiKey,
                    allow_local_endpoint: isLocalCapable ? allowLocalEndpoint : false,
                    ssrf_allowlist: isLocalCapable ? ssrfAllowlist : [],
                }),
            });
            const body = (await res.json().catch(() => null)) as {
                aiConfig?: AiProviderConfigSummary;
                message?: string;
                errors?: Record<string, string[] | string>;
            } | null;

            if (!res.ok || !body?.aiConfig) {
                const firstErr = body?.errors ? Object.values(body.errors)[0] : null;
                const msg =
                    (Array.isArray(firstErr) ? firstErr[0] : firstErr) || body?.message || t('aiSettings.saveFailed');
                setErrorMessage(msg);
                return;
            }

            setConfig(body.aiConfig);
            setEnabled(body.aiConfig.enabled);
            setProvider((body.aiConfig.provider as AiProviderType) || 'openai');
            setBaseUrl(body.aiConfig.base_url ?? '');
            setChatModel(body.aiConfig.chat_model ?? '');
            setEmbeddingModel(body.aiConfig.embedding_model ?? '');
            setAllowLocalEndpoint(body.aiConfig.allow_local_endpoint);
            setAllowlistText((body.aiConfig.ssrf_allowlist ?? []).join('\n'));
            setApiKey('');
            setClearApiKey(false);
            toast.success(t('aiSettings.savedToast'));
        } catch {
            setErrorMessage(t('aiSettings.saveFailed'));
        } finally {
            setSaving(false);
        }
    };

    const handleTestConnection = async () => {
        if (!canManage || testing) return;
        setTesting(true);
        setTestResult(null);
        setErrorMessage(null);
        try {
            const res = await fetch(`${endpointBase}/test`, {
                method: 'POST',
                credentials: 'same-origin',
                headers: buildJsonHeaders(),
            });
            const body = (await res.json().catch(() => null)) as AiConnectionTestResult | null;
            if (!body) {
                setErrorMessage(t('aiSettings.testFailed'));
                return;
            }
            setTestResult(body);
        } catch {
            setErrorMessage(t('aiSettings.testFailed'));
        } finally {
            setTesting(false);
        }
    };

    return (
        <Card data-testid={`ai-provider-settings-card-${scope}`}>
            <CardHeader>
                <div className="flex flex-wrap items-center justify-between gap-2">
                    <CardTitle className="flex items-center gap-2 text-base">
                        <Sparkles className="h-4 w-4 text-[var(--accent-fg)]" />
                        <span>{scope === 'system' ? t('aiSettings.systemTitle') : t('aiSettings.orgTitle')}</span>
                    </CardTitle>
                    <Badge variant={enabled ? 'default' : 'outline'}>
                        {enabled ? t('aiSettings.statusEnabled') : t('aiSettings.statusDisabled')}
                    </Badge>
                </div>
                <CardDescription>
                    {scope === 'system' ? t('aiSettings.systemDesc') : t('aiSettings.orgDesc')}
                </CardDescription>
            </CardHeader>

            <CardContent>
                <form onSubmit={(e) => void handleSave(e)} className="space-y-4">
                    <div className="flex items-start justify-between gap-4 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3.5">
                        <div className="space-y-0.5">
                            <Label htmlFor={`ai-enabled-${scope}`} className="text-sm font-medium">
                                {t('aiSettings.enableLabel')}
                            </Label>
                            <p className="text-xs text-[var(--text-muted)]">{t('aiSettings.enableHelp')}</p>
                        </div>
                        <Switch
                            id={`ai-enabled-${scope}`}
                            disabled={!canManage}
                            checked={enabled}
                            onCheckedChange={setEnabled}
                            data-testid={`ai-enabled-switch-${scope}`}
                        />
                    </div>

                    <div className="grid gap-4 sm:grid-cols-2">
                        <div className="space-y-1.5">
                            <Label htmlFor={`ai-provider-${scope}`}>{t('aiSettings.providerLabel')}</Label>
                            <Select
                                value={provider}
                                onValueChange={(v) => handleProviderChange(v as AiProviderType)}
                                disabled={!canManage}
                            >
                                <SelectTrigger id={`ai-provider-${scope}`} data-testid={`ai-provider-select-${scope}`}>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="openai">OpenAI (BYOK)</SelectItem>
                                    <SelectItem value="anthropic">Anthropic (BYOK)</SelectItem>
                                    <SelectItem value="ollama">Ollama (Local / Self-Hosted)</SelectItem>
                                    <SelectItem value="vllm">vLLM (Local / LAN)</SelectItem>
                                    <SelectItem value="openai_compatible">OpenAI-Compatible Endpoint</SelectItem>
                                </SelectContent>
                            </Select>
                        </div>

                        <div className="space-y-1.5">
                            <Label htmlFor={`ai-base-url-${scope}`}>{t('aiSettings.baseUrlLabel')}</Label>
                            <Input
                                id={`ai-base-url-${scope}`}
                                disabled={!canManage}
                                value={baseUrl}
                                onChange={(e) => setBaseUrl(e.target.value)}
                                placeholder={DEFAULT_URLS[provider]}
                                data-testid={`ai-base-url-input-${scope}`}
                            />
                        </div>
                    </div>

                    <div className="grid gap-4 sm:grid-cols-2">
                        <div className="space-y-1.5">
                            <Label htmlFor={`ai-chat-model-${scope}`}>{t('aiSettings.chatModelLabel')}</Label>
                            <Input
                                id={`ai-chat-model-${scope}`}
                                disabled={!canManage}
                                value={chatModel}
                                onChange={(e) => setChatModel(e.target.value)}
                                placeholder={
                                    provider === 'anthropic'
                                        ? 'claude-3-5-sonnet-latest'
                                        : provider === 'ollama'
                                          ? 'llama3.2'
                                          : 'gpt-4o-mini'
                                }
                                data-testid={`ai-chat-model-input-${scope}`}
                            />
                        </div>

                        <div className="space-y-1.5">
                            <Label htmlFor={`ai-embedding-model-${scope}`}>{t('aiSettings.embeddingModelLabel')}</Label>
                            <Input
                                id={`ai-embedding-model-${scope}`}
                                disabled={!canManage || provider === 'anthropic'}
                                value={embeddingModel}
                                onChange={(e) => setEmbeddingModel(e.target.value)}
                                placeholder={provider === 'ollama' ? 'nomic-embed-text' : 'text-embedding-3-small'}
                                data-testid={`ai-embedding-model-input-${scope}`}
                            />
                        </div>
                    </div>

                    <div className="space-y-1.5">
                        <div className="flex items-center justify-between gap-2">
                            <Label htmlFor={`ai-api-key-${scope}`} className="flex items-center gap-1.5">
                                <KeyRound className="h-3.5 w-3.5 text-[var(--text-muted)]" />
                                <span>{t('aiSettings.apiKeyLabel')}</span>
                            </Label>
                            {config.has_api_key && !clearApiKey && (
                                <Badge
                                    variant="outline"
                                    className="border-[var(--status-done-fg)]/40 bg-[var(--status-done-bg)] text-[10px] text-[var(--status-done-fg)]"
                                    data-testid={`ai-key-configured-badge-${scope}`}
                                >
                                    {t('aiSettings.keyConfigured')}
                                </Badge>
                            )}
                        </div>
                        <div className="flex flex-wrap items-center gap-2">
                            <Input
                                id={`ai-api-key-${scope}`}
                                type="password"
                                autoComplete="off"
                                disabled={!canManage || clearApiKey}
                                value={apiKey}
                                onChange={(e) => setApiKey(e.target.value)}
                                placeholder={
                                    config.has_api_key ? '•••••••• (unchanged)' : t('aiSettings.apiKeyPlaceholder')
                                }
                                className="min-w-[220px] flex-1"
                                data-testid={`ai-api-key-input-${scope}`}
                            />
                            {canManage && config.has_api_key && (
                                <Button
                                    type="button"
                                    size="sm"
                                    variant={clearApiKey ? 'destructive' : 'outline'}
                                    onClick={() => {
                                        setClearApiKey((prev) => !prev);
                                        setApiKey('');
                                    }}
                                >
                                    {clearApiKey ? t('common.cancel') : t('aiSettings.clearKey')}
                                </Button>
                            )}
                        </div>
                    </div>

                    {isLocalCapable && (
                        <div className="space-y-3 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-3.5">
                            <div className="flex items-start justify-between gap-4">
                                <div className="space-y-0.5">
                                    <Label htmlFor={`ai-allow-local-${scope}`} className="text-xs font-semibold">
                                        {t('aiSettings.allowLocalLabel')}
                                    </Label>
                                    <p className="text-[11px] leading-relaxed text-[var(--text-muted)]">
                                        {t('aiSettings.allowLocalHelp')}
                                    </p>
                                </div>
                                <Switch
                                    id={`ai-allow-local-${scope}`}
                                    disabled={!canManage}
                                    checked={allowLocalEndpoint}
                                    onCheckedChange={setAllowLocalEndpoint}
                                    data-testid={`ai-allow-local-switch-${scope}`}
                                />
                            </div>

                            {allowLocalEndpoint && (
                                <div className="space-y-1.5">
                                    <Label htmlFor={`ai-ssrf-allowlist-${scope}`} className="text-xs">
                                        {t('aiSettings.ssrfAllowlistLabel')}
                                    </Label>
                                    <Textarea
                                        id={`ai-ssrf-allowlist-${scope}`}
                                        disabled={!canManage}
                                        value={allowlistText}
                                        onChange={(e) => setAllowlistText(e.target.value)}
                                        placeholder="127.0.0.1&#10;10.0.0.0/8&#10;ollama.internal"
                                        rows={2}
                                        className="font-mono text-xs"
                                        data-testid={`ai-ssrf-allowlist-input-${scope}`}
                                    />
                                </div>
                            )}
                        </div>
                    )}

                    {errorMessage && (
                        <div
                            className="flex items-center gap-2 rounded-md border border-[var(--danger-fg)]/35 bg-[var(--danger-bg)] px-3 py-2 text-xs text-[var(--danger-fg)]"
                            role="alert"
                        >
                            <ShieldAlert className="h-4 w-4 shrink-0" />
                            <span>{errorMessage}</span>
                        </div>
                    )}

                    {testResult && (
                        <div
                            className={`flex items-center gap-2 rounded-md border px-3 py-2 text-xs ${
                                testResult.ok
                                    ? 'border-[var(--status-done-fg)]/30 bg-[var(--status-done-bg)] text-[var(--status-done-fg)]'
                                    : 'border-[var(--danger-fg)]/35 bg-[var(--danger-bg)] text-[var(--danger-fg)]'
                            }`}
                            data-testid={`ai-test-result-${scope}`}
                        >
                            {testResult.ok ? (
                                <CheckCircle2 className="h-4 w-4 shrink-0" />
                            ) : (
                                <ShieldAlert className="h-4 w-4 shrink-0" />
                            )}
                            <span className="flex-1">{testResult.message}</span>
                            <span className="font-mono text-[11px] tabular-nums">{testResult.latency_ms}ms</span>
                        </div>
                    )}

                    {canManage && (
                        <div className="flex flex-wrap items-center justify-end gap-2 pt-1">
                            <Button
                                type="button"
                                size="sm"
                                variant="outline"
                                disabled={testing || saving}
                                onClick={() => void handleTestConnection()}
                                data-testid={`ai-test-connection-btn-${scope}`}
                            >
                                {testing ? (
                                    <Loader2 className="mr-1.5 h-3.5 w-3.5 animate-spin" />
                                ) : (
                                    <Wifi className="mr-1.5 h-3.5 w-3.5" />
                                )}
                                {t('aiSettings.testConnection')}
                            </Button>
                            <Button
                                type="submit"
                                size="sm"
                                disabled={saving}
                                data-testid={`ai-save-config-btn-${scope}`}
                            >
                                {saving && <Loader2 className="mr-1.5 h-3.5 w-3.5 animate-spin" />}
                                {saving ? t('common.saving') : t('common.save')}
                            </Button>
                        </div>
                    )}
                </form>
            </CardContent>
        </Card>
    );
}
