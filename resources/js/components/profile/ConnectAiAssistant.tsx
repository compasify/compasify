import { router } from '@inertiajs/react';
import { Copy, Sparkles } from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';

import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { useTranslation } from '@/i18n';

const ASSISTANT_SCOPES = [
    'read:user',
    'read:projects',
    'read:issues',
    'write:issues',
    'read:comments',
    'write:comments',
    'read:docs',
    'write:docs',
];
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

export function ConnectAiAssistant({ url, token }: { url: string | null; token: string | null }) {
    const { t } = useTranslation();
    const [creating, setCreating] = useState(false);

    const createKey = () =>
        router.post(
            '/profile/api-tokens',
            {
                name: t('connectAi.keyName'),
                scopes: ASSISTANT_SCOPES,
                project_ids: null,
                expires_in_days: KEY_LIFETIME_DAYS,
            },
            {
                preserveScroll: true,
                onStart: () => setCreating(true),
                onFinish: () => setCreating(false),
            },
        );

    const copy = async (text: string) => {
        try {
            await navigator.clipboard.writeText(text);
            toast.success(t('common.copied'));
        } catch {
            toast.error(t('connectAi.copyFailed'));
        }
    };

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
                                <Button type="button" size="sm" disabled={creating} onClick={createKey}>
                                    {t('connectAi.createKey')}
                                </Button>
                            )}
                        </div>
                        <Tabs defaultValue="claude-code">
                            <TabsList>
                                {assistantSetups(url, '').map(({ id, label }) => (
                                    <TabsTrigger key={id} value={id}>
                                        {label}
                                    </TabsTrigger>
                                ))}
                            </TabsList>
                            {assistantSetups(url, token ?? t('connectAi.keyPlaceholder')).map(({ id, text }) => (
                                <TabsContent key={id} value={id} className="space-y-2">
                                    <p className="text-xs text-[var(--text-muted)]">{t(`connectAi.where.${id}`)}</p>
                                    <div className="flex items-start gap-2">
                                        <pre className="min-w-0 flex-1 overflow-x-auto rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3 font-mono text-xs whitespace-pre-wrap break-all">
                                            {text}
                                        </pre>
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="outline"
                                            onClick={() => void copy(text)}
                                        >
                                            <Copy className="h-3.5 w-3.5" />
                                            <span>{t('common.copy')}</span>
                                        </Button>
                                    </div>
                                </TabsContent>
                            ))}
                        </Tabs>
                        <p className="text-xs text-[var(--text-muted)]">{t('connectAi.example')}</p>
                    </>
                )}
            </CardContent>
        </Card>
    );
}
