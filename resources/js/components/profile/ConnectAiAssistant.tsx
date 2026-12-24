import { router } from '@inertiajs/react';
import { Sparkles } from 'lucide-react';
import { useState } from 'react';

import {
    AssistantToolPicker,
    everydayTools,
    scopesFor,
    selectionToSave,
} from '@/components/profile/AssistantToolPicker';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { CopyableText } from '@/components/ui/copyable-text';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { useTranslation } from '@/i18n';
import type { AssistantTool } from '@/types/org';

const KEY_LIFETIME_DAYS = 90;

export function assistantSetups(url: string, token: string) {
    const server = { url, headers: { Authorization: `Bearer ${token}` } };
    return [
        {
            id: 'claude-code' as const,
            label: 'Claude Code',
            text: `claude mcp add --transport http compasify ${url} --header "Authorization: Bearer ${token}"`,
        },
        {
            id: 'cursor' as const,
            label: 'Cursor',
            text: JSON.stringify({ mcpServers: { compasify: server } }, null, 2),
        },
        {
            id: 'vscode' as const,
            label: 'VS Code',
            text: JSON.stringify({ servers: { compasify: { type: 'http', ...server } } }, null, 2),
        },
    ];
}

/** The separate values an assistant without a ready-made setup asks for. */
export function manualFields(url: string, token: string) {
    return [
        { id: 'url' as const, text: url },
        { id: 'headerName' as const, text: 'Authorization' },
        { id: 'headerValue' as const, text: `Bearer ${token}` },
    ];
}

export function ConnectAiAssistant({
    url,
    token,
    tools,
}: {
    url: string | null;
    token: string | null;
    tools: AssistantTool[];
}) {
    const { t } = useTranslation();
    const [creating, setCreating] = useState(false);
    const [chosen, setChosen] = useState(() => everydayTools(tools));
    const shownToken = token ?? t('connectAi.keyPlaceholder');

    const createKey = () =>
        router.post(
            '/profile/api-tokens',
            {
                name: t('connectAi.keyName'),
                scopes: scopesFor(tools, chosen),
                mcp_tools: selectionToSave(tools, chosen),
                project_ids: null,
                expires_in_days: KEY_LIFETIME_DAYS,
            },
            {
                preserveScroll: true,
                onStart: () => setCreating(true),
                onFinish: () => setCreating(false),
            },
        );

    return (
        <Card id="connect-ai" data-testid="connect-ai-card">
            <CardHeader>
                <CardTitle className="flex items-center gap-2">
                    <Sparkles className="h-4 w-4 text-[var(--accent-fg)]" />
                    <span>{t('connectAi.title')}</span>
                </CardTitle>
                <CardDescription>{t('connectAi.subtitle')}</CardDescription>
            </CardHeader>
            <CardContent className="space-y-4">
                {url === null ? (
                    <p className="text-sm text-[var(--text-muted)]">{t('connectAi.disabled')}</p>
                ) : (
                    <>
                        <div className="flex flex-wrap items-center justify-between gap-3">
                            <p className="max-w-prose text-sm text-[var(--text-secondary)]">
                                {token ? t('connectAi.keyReady') : t('connectAi.keyIntro', { days: KEY_LIFETIME_DAYS })}
                            </p>
                            {!token && (
                                <Button
                                    type="button"
                                    size="sm"
                                    disabled={creating || chosen.size === 0}
                                    onClick={createKey}
                                >
                                    {t('connectAi.createKey')}
                                </Button>
                            )}
                        </div>
                        {!token && <AssistantToolPicker tools={tools} chosen={chosen} onChange={setChosen} />}
                        <Tabs defaultValue="claude-code">
                            <TabsList className="max-w-full overflow-x-auto max-sm:gap-0">
                                {assistantSetups(url, '').map(({ id, label }) => (
                                    <TabsTrigger key={id} value={id} className="shrink-0 whitespace-nowrap max-sm:px-2">
                                        {label}
                                    </TabsTrigger>
                                ))}
                                <TabsTrigger value="manual" className="shrink-0 whitespace-nowrap max-sm:px-2">
                                    {t('connectAi.manual')}
                                </TabsTrigger>
                            </TabsList>
                            {assistantSetups(url, shownToken).map(({ id, text }) => (
                                <TabsContent key={id} value={id} className="space-y-2">
                                    <p className="text-xs text-[var(--text-muted)]">{t(`connectAi.where.${id}`)}</p>
                                    <CopyableText text={text} />
                                </TabsContent>
                            ))}
                            <TabsContent value="manual" className="space-y-3">
                                <p className="text-xs text-[var(--text-muted)]">{t('connectAi.where.manual')}</p>
                                {manualFields(url, shownToken).map(({ id, text }) => (
                                    <div key={id} className="space-y-1.5">
                                        <p className="text-xs font-medium text-[var(--text-secondary)]">
                                            {t(`connectAi.fields.${id}`)}
                                        </p>
                                        <CopyableText text={text} label={t(`connectAi.fields.${id}`)} />
                                    </div>
                                ))}
                            </TabsContent>
                        </Tabs>
                        <p className="text-xs text-[var(--text-muted)]">{t('connectAi.example')}</p>
                    </>
                )}
            </CardContent>
        </Card>
    );
}
