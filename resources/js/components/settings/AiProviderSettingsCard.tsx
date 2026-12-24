import { Check, CheckCircle2, ChevronsUpDown, Loader2, RefreshCw, ShieldAlert, Wifi } from 'lucide-react';
import { useMemo, useState } from 'react';
import { toast } from 'sonner';
import {
    SettingsBody,
    SettingsCard,
    SettingsField,
    SettingsNote,
    SettingsSaveBar,
    SettingsToggle,
} from '@/components/settings/SettingsPrimitives';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Command, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList } from '@/components/ui/command';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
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
    latency_ms?: number;
    chat_ok: boolean;
    embedding_ok: boolean | null;
    message: string;
}

export interface AiProviderModelOption {
    id: string;
    label?: string | null;
    owned_by?: string | null;
}

interface ApiErrorPayload {
    message?: string;
    errors?: Record<string, string[] | string>;
}

export function extractApiError(body: ApiErrorPayload | null, fallback: string): string {
    const firstErr = body?.errors ? Object.values(body.errors)[0] : null;
    return (Array.isArray(firstErr) ? firstErr[0] : firstErr) || body?.message || fallback;
}

export function shouldOfferEnableLocalHint({
    canManage,
    isLocalCapable,
    allowLocalEndpoint,
    message,
}: {
    canManage: boolean;
    isLocalCapable: boolean;
    allowLocalEndpoint: boolean;
    message: string | null;
}): boolean {
    return (
        canManage &&
        isLocalCapable &&
        !allowLocalEndpoint &&
        message !== null &&
        /SSRF/i.test(message) &&
        !/metadata/i.test(message)
    );
}

function ModelPickerInput({
    id,
    testId,
    pickerTestId,
    value,
    onChange,
    placeholder,
    disabled,
    models,
    open,
    onOpenChange,
    selectLabel,
    searchPlaceholder,
    emptyText,
}: {
    id: string;
    testId: string;
    pickerTestId: string;
    value: string;
    onChange: (next: string) => void;
    placeholder: string;
    disabled: boolean;
    models: AiProviderModelOption[];
    open: boolean;
    onOpenChange: (next: boolean) => void;
    selectLabel: string;
    searchPlaceholder: string;
    emptyText: string;
}) {
    return (
        <div className="flex items-center gap-1.5">
            <Input
                id={id}
                disabled={disabled}
                value={value}
                onChange={(e) => onChange(e.target.value)}
                placeholder={placeholder}
                className="min-w-0 flex-1"
                data-testid={testId}
            />
            {models.length > 0 && !disabled && (
                <Popover open={open} onOpenChange={onOpenChange}>
                    <PopoverTrigger asChild>
                        <Button
                            type="button"
                            variant="outline"
                            size="icon"
                            className="h-9 w-9 shrink-0"
                            aria-label={selectLabel}
                            data-testid={pickerTestId}
                        >
                            <ChevronsUpDown className="h-4 w-4 text-[var(--text-muted)]" />
                        </Button>
                    </PopoverTrigger>
                    <PopoverContent align="end" className="w-80 max-w-[calc(100vw-2rem)] p-0">
                        <Command>
                            <CommandInput placeholder={searchPlaceholder} />
                            <CommandList className="max-h-64">
                                <CommandEmpty>{emptyText}</CommandEmpty>
                                <CommandGroup>
                                    {models.map((model) => {
                                        const subtitle = [model.label, model.owned_by].filter(Boolean).join(' · ');
                                        return (
                                            <CommandItem
                                                key={model.id}
                                                value={`${model.id} ${model.label ?? ''} ${model.owned_by ?? ''}`}
                                                onSelect={() => {
                                                    onChange(model.id);
                                                    onOpenChange(false);
                                                }}
                                                className="items-start gap-2"
                                            >
                                                <Check
                                                    className={`mt-0.5 h-3.5 w-3.5 shrink-0 text-[var(--accent-fg)] ${
                                                        value === model.id ? 'opacity-100' : 'opacity-0'
                                                    }`}
                                                />
                                                <div className="min-w-0 flex-1">
                                                    <div className="truncate font-mono text-xs">{model.id}</div>
                                                    {subtitle && (
                                                        <div className="truncate text-[11px] text-[var(--text-muted)]">
                                                            {subtitle}
                                                        </div>
                                                    )}
                                                </div>
                                            </CommandItem>
                                        );
                                    })}
                                </CommandGroup>
                            </CommandList>
                        </Command>
                    </PopoverContent>
                </Popover>
            )}
        </div>
    );
}

const DEFAULT_URLS: Record<AiProviderType, string> = {
    openai: 'https://api.openai.com/v1',
    anthropic: 'https://api.anthropic.com/v1',
    ollama: 'http://127.0.0.1:11434',
    vllm: 'http://127.0.0.1:8000/v1',
    openai_compatible: 'http://127.0.0.1:8000/v1',
};

export function AiProviderSettingsCard({
    id,
    scope,
    initialConfig,
    endpointBase,
    canManage = true,
}: {
    id?: string;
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
    const [testedWithUnsavedDraft, setTestedWithUnsavedDraft] = useState(false);
    const [errorMessage, setErrorMessage] = useState<string | null>(null);
    const [availableModels, setAvailableModels] = useState<AiProviderModelOption[]>([]);
    const [modelsFetched, setModelsFetched] = useState(false);
    const [loadingModels, setLoadingModels] = useState(false);
    const [chatPickerOpen, setChatPickerOpen] = useState(false);
    const [embeddingPickerOpen, setEmbeddingPickerOpen] = useState(false);

    const isLocalCapable = provider === 'ollama' || provider === 'vllm' || provider === 'openai_compatible';

    const parsedAllowlist = useMemo(
        () =>
            allowlistText
                .split(/[\n,]+/)
                .map((s) => s.trim())
                .filter(Boolean),
        [allowlistText],
    );

    const hasEdits = useMemo(() => {
        const effectiveAllowLocal = isLocalCapable ? allowLocalEndpoint : false;
        const effectiveAllowlist = isLocalCapable ? parsedAllowlist : [];
        const savedAllowlist = config.ssrf_allowlist ?? [];
        const allowlistChanged =
            effectiveAllowlist.length !== savedAllowlist.length ||
            effectiveAllowlist.some((item, idx) => item !== savedAllowlist[idx]);
        return (
            enabled !== config.enabled ||
            provider !== ((config.provider as AiProviderType) || 'openai') ||
            baseUrl.trim() !== (config.base_url ?? '').trim() ||
            chatModel.trim() !== (config.chat_model ?? '').trim() ||
            embeddingModel.trim() !== (config.embedding_model ?? '').trim() ||
            Boolean(apiKey.trim()) ||
            clearApiKey ||
            effectiveAllowLocal !== config.allow_local_endpoint ||
            allowlistChanged
        );
    }, [
        allowLocalEndpoint,
        apiKey,
        baseUrl,
        chatModel,
        clearApiKey,
        config,
        embeddingModel,
        enabled,
        isLocalCapable,
        parsedAllowlist,
        provider,
    ]);
    // Defaults that were never stored still differ from what the server uses.
    const hasUnsavedChanges = config.updated_at == null || hasEdits;

    const buildDraftPayload = () => ({
        enabled,
        provider,
        base_url: baseUrl.trim() || null,
        chat_model: chatModel.trim() || null,
        embedding_model: embeddingModel.trim() || null,
        ...(apiKey.trim() ? { api_key: apiKey.trim() } : {}),
        clear_api_key: clearApiKey,
        allow_local_endpoint: isLocalCapable ? allowLocalEndpoint : false,
        ssrf_allowlist: isLocalCapable ? parsedAllowlist : [],
    });

    const handleProviderChange = (next: AiProviderType) => {
        setProvider(next);
        if (next === 'openai' || next === 'anthropic') {
            setAllowLocalEndpoint(false);
        }
        setTestResult(null);
        setTestedWithUnsavedDraft(false);
        setErrorMessage(null);
        setAvailableModels([]);
        setModelsFetched(false);
    };

    const handleSave = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!canManage || saving) return;
        setSaving(true);
        setErrorMessage(null);
        setTestResult(null);
        setTestedWithUnsavedDraft(false);

        try {
            const res = await fetch(endpointBase, {
                method: 'PATCH',
                credentials: 'same-origin',
                headers: buildJsonHeaders(),
                body: JSON.stringify(buildDraftPayload()),
            });
            const body = (await res.json().catch(() => null)) as
                | ({ aiConfig?: AiProviderConfigSummary } & ApiErrorPayload)
                | null;

            if (!res.ok || !body?.aiConfig) {
                setErrorMessage(extractApiError(body, t('aiSettings.saveFailed')));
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
        const usedUnsavedDraft = hasUnsavedChanges;
        setTesting(true);
        setTestResult(null);
        setTestedWithUnsavedDraft(false);
        setErrorMessage(null);
        try {
            const res = await fetch(`${endpointBase}/test`, {
                method: 'POST',
                credentials: 'same-origin',
                headers: buildJsonHeaders(),
                body: JSON.stringify(buildDraftPayload()),
            });
            const body = (await res.json().catch(() => null)) as
                | (Partial<AiConnectionTestResult> & ApiErrorPayload)
                | null;
            if (body && typeof body.ok === 'boolean' && typeof body.message === 'string') {
                setTestResult({
                    ok: body.ok,
                    latency_ms: typeof body.latency_ms === 'number' ? body.latency_ms : undefined,
                    chat_ok: Boolean(body.chat_ok),
                    embedding_ok: typeof body.embedding_ok === 'boolean' ? body.embedding_ok : null,
                    message: body.message,
                });
                setTestedWithUnsavedDraft(usedUnsavedDraft);
                return;
            }
            setErrorMessage(extractApiError(body, t('aiSettings.testFailed')));
        } catch {
            setErrorMessage(t('aiSettings.testFailed'));
        } finally {
            setTesting(false);
        }
    };

    const handleFetchModels = async (openTarget?: 'chat' | 'embedding') => {
        if (!canManage || loadingModels) return;
        setLoadingModels(true);
        setErrorMessage(null);
        try {
            const res = await fetch(`${endpointBase}/models`, {
                method: 'POST',
                credentials: 'same-origin',
                headers: buildJsonHeaders(),
                body: JSON.stringify(buildDraftPayload()),
            });
            const body = (await res.json().catch(() => null)) as
                | ({ models?: AiProviderModelOption[] } & ApiErrorPayload)
                | null;
            if (!res.ok || !Array.isArray(body?.models)) {
                setErrorMessage(extractApiError(body, t('aiSettings.fetchModelsFailed')));
                return;
            }
            setAvailableModels(body.models);
            setModelsFetched(true);
            if (body.models.length > 0) {
                if (openTarget === 'chat') setChatPickerOpen(true);
                else if (openTarget === 'embedding') setEmbeddingPickerOpen(true);
            }
        } catch {
            setErrorMessage(t('aiSettings.fetchModelsFailed'));
        } finally {
            setLoadingModels(false);
        }
    };

    const activeFailureMessage = errorMessage ?? (testResult && !testResult.ok ? testResult.message : null);
    const showEnableLocalHint = shouldOfferEnableLocalHint({
        canManage,
        isLocalCapable,
        allowLocalEndpoint,
        message: activeFailureMessage,
    });

    return (
        <SettingsCard
            id={id}
            className={id ? 'scroll-mt-6' : undefined}
            title={scope === 'system' ? t('aiSettings.systemTitle') : undefined}
            description={scope === 'system' ? t('aiSettings.systemDesc') : undefined}
            data-testid={`ai-provider-settings-card-${scope}`}
        >
            <form onSubmit={(e) => void handleSave(e)}>
                <SettingsToggle
                    id={`ai-enabled-${scope}`}
                    label={t('aiSettings.enableLabel')}
                    description={t('aiSettings.enableHelp')}
                    disabled={!canManage}
                    checked={enabled}
                    onCheckedChange={setEnabled}
                    className={scope === 'system' ? undefined : 'border-t-0'}
                    data-testid={`ai-enabled-switch-${scope}`}
                />

                <SettingsBody className="grid gap-4 space-y-0 border-t border-[var(--border-subtle)] pt-4 sm:grid-cols-2">
                    <SettingsField id={`ai-provider-${scope}`} label={t('aiSettings.providerLabel')}>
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
                    </SettingsField>
                    <SettingsField id={`ai-base-url-${scope}`} label={t('aiSettings.baseUrlLabel')}>
                        <Input
                            id={`ai-base-url-${scope}`}
                            disabled={!canManage}
                            value={baseUrl}
                            onChange={(e) => {
                                setBaseUrl(e.target.value);
                                setTestResult(null);
                                setTestedWithUnsavedDraft(false);
                                setErrorMessage(null);
                                setAvailableModels([]);
                                setModelsFetched(false);
                            }}
                            placeholder={DEFAULT_URLS[provider]}
                            data-testid={`ai-base-url-input-${scope}`}
                        />
                    </SettingsField>
                    <div className="min-w-0 space-y-1.5">
                        <div className="flex min-h-6 items-center justify-between gap-2">
                            <Label htmlFor={`ai-chat-model-${scope}`}>{t('aiSettings.chatModelLabel')}</Label>
                            {canManage && (
                                <Button
                                    type="button"
                                    variant="ghost"
                                    size="sm"
                                    disabled={loadingModels || saving}
                                    onClick={() => void handleFetchModels('chat')}
                                    className="-my-1 gap-1 px-1.5 text-[var(--accent-fg)]"
                                    data-testid={`ai-fetch-models-btn-${scope}`}
                                >
                                    {loadingModels ? (
                                        <Loader2 className="h-3 w-3 animate-spin" />
                                    ) : (
                                        <RefreshCw className="h-3 w-3" />
                                    )}
                                    <span>
                                        {t('aiSettings.fetchModels')}
                                        {modelsFetched && availableModels.length > 0
                                            ? ` (${availableModels.length})`
                                            : ''}
                                    </span>
                                </Button>
                            )}
                        </div>
                        <ModelPickerInput
                            id={`ai-chat-model-${scope}`}
                            testId={`ai-chat-model-input-${scope}`}
                            pickerTestId={`ai-chat-model-picker-btn-${scope}`}
                            disabled={!canManage}
                            value={chatModel}
                            onChange={setChatModel}
                            placeholder={
                                provider === 'anthropic'
                                    ? 'claude-3-5-sonnet-latest'
                                    : provider === 'ollama'
                                      ? 'llama3.2'
                                      : 'gpt-4o-mini'
                            }
                            models={availableModels}
                            open={chatPickerOpen}
                            onOpenChange={setChatPickerOpen}
                            selectLabel={t('aiSettings.selectModel')}
                            searchPlaceholder={t('aiSettings.searchModelsPlaceholder')}
                            emptyText={t('common.noResults')}
                        />
                        {modelsFetched && availableModels.length === 0 && (
                            <p className="text-xs text-[var(--text-muted)]">{t('aiSettings.noModelsReturned')}</p>
                        )}
                    </div>
                    <div className="min-w-0 space-y-1.5">
                        <div className="flex min-h-6 items-center">
                            <Label htmlFor={`ai-embedding-model-${scope}`}>{t('aiSettings.embeddingModelLabel')}</Label>
                        </div>
                        <ModelPickerInput
                            id={`ai-embedding-model-${scope}`}
                            testId={`ai-embedding-model-input-${scope}`}
                            pickerTestId={`ai-embedding-model-picker-btn-${scope}`}
                            disabled={!canManage || provider === 'anthropic'}
                            value={embeddingModel}
                            onChange={setEmbeddingModel}
                            placeholder={provider === 'ollama' ? 'nomic-embed-text' : 'text-embedding-3-small'}
                            models={availableModels}
                            open={embeddingPickerOpen}
                            onOpenChange={setEmbeddingPickerOpen}
                            selectLabel={t('aiSettings.selectModel')}
                            searchPlaceholder={t('aiSettings.searchModelsPlaceholder')}
                            emptyText={t('common.noResults')}
                        />
                    </div>
                    <div className="min-w-0 space-y-1.5 sm:col-span-2">
                        <div className="flex items-center gap-2">
                            <Label htmlFor={`ai-api-key-${scope}`}>{t('aiSettings.apiKeyLabel')}</Label>
                            {config.has_api_key && !clearApiKey && (
                                <Badge variant="success" data-testid={`ai-key-configured-badge-${scope}`}>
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
                                    config.has_api_key
                                        ? t('systemSocial.secretSavedPlaceholder')
                                        : t('aiSettings.apiKeyPlaceholder')
                                }
                                className="min-w-48 flex-1"
                                data-testid={`ai-api-key-input-${scope}`}
                            />
                            {canManage && config.has_api_key && (
                                <Button
                                    type="button"
                                    size="default"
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
                </SettingsBody>

                {isLocalCapable && (
                    <SettingsToggle
                        id={`ai-allow-local-${scope}`}
                        label={t('aiSettings.allowLocalLabel')}
                        description={t('aiSettings.allowLocalHelp')}
                        disabled={!canManage}
                        checked={allowLocalEndpoint}
                        onCheckedChange={(checked) => {
                            setAllowLocalEndpoint(checked);
                            setTestResult(null);
                            setTestedWithUnsavedDraft(false);
                            setErrorMessage(null);
                        }}
                        data-testid={`ai-allow-local-switch-${scope}`}
                    >
                        {allowLocalEndpoint && (
                            <SettingsField id={`ai-ssrf-allowlist-${scope}`} label={t('aiSettings.ssrfAllowlistLabel')}>
                                <Textarea
                                    id={`ai-ssrf-allowlist-${scope}`}
                                    disabled={!canManage}
                                    value={allowlistText}
                                    onChange={(e) => {
                                        setAllowlistText(e.target.value);
                                        setTestResult(null);
                                        setTestedWithUnsavedDraft(false);
                                        setErrorMessage(null);
                                    }}
                                    placeholder="127.0.0.1&#10;10.0.0.0/8&#10;ollama.internal"
                                    rows={2}
                                    className="font-mono text-xs"
                                    data-testid={`ai-ssrf-allowlist-input-${scope}`}
                                />
                            </SettingsField>
                        )}
                    </SettingsToggle>
                )}

                {(errorMessage || testResult || showEnableLocalHint) && (
                    <SettingsBody className="space-y-2 border-t border-[var(--border-subtle)] pt-4">
                        {errorMessage && (
                            <SettingsNote icon={ShieldAlert} tone="danger" role="alert">
                                {errorMessage}
                            </SettingsNote>
                        )}
                        {testResult && (
                            <SettingsNote
                                icon={testResult.ok ? CheckCircle2 : ShieldAlert}
                                tone={testResult.ok ? 'success' : 'danger'}
                                data-testid={`ai-test-result-${scope}`}
                            >
                                <div className="flex items-start justify-between gap-2">
                                    <span className="min-w-0 wrap-anywhere">{testResult.message}</span>
                                    {testResult.latency_ms !== undefined && (
                                        <span className="shrink-0 font-mono text-[11px] tabular-nums">
                                            {testResult.latency_ms}ms
                                        </span>
                                    )}
                                </div>
                            </SettingsNote>
                        )}
                        {testResult?.ok && testedWithUnsavedDraft && hasUnsavedChanges && (
                            <p
                                className="text-xs text-[var(--text-muted)]"
                                data-testid={`ai-unsaved-test-hint-${scope}`}
                            >
                                {t('aiSettings.unsavedTestHint')}
                            </p>
                        )}
                        {showEnableLocalHint && (
                            <SettingsNote data-testid={`ai-enable-local-hint-${scope}`}>
                                <div className="flex flex-wrap items-center justify-between gap-2">
                                    <span className="min-w-0 flex-1 basis-60">{t('aiSettings.ssrfLocalHint')}</span>
                                    <Button
                                        type="button"
                                        size="sm"
                                        variant="outline"
                                        className="shrink-0"
                                        onClick={() => {
                                            setAllowLocalEndpoint(true);
                                            setErrorMessage(null);
                                            setTestResult(null);
                                            setTestedWithUnsavedDraft(false);
                                        }}
                                        data-testid={`ai-enable-local-hint-btn-${scope}`}
                                    >
                                        {t('aiSettings.enableLocalAction')}
                                    </Button>
                                </div>
                            </SettingsNote>
                        )}
                    </SettingsBody>
                )}

                {canManage && (
                    <SettingsSaveBar dirty={hasEdits} processing={saving} data-testid={`ai-save-config-btn-${scope}`}>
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
                    </SettingsSaveBar>
                )}
            </form>
        </SettingsCard>
    );
}
