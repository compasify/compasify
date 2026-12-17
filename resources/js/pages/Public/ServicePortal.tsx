import { Head } from '@inertiajs/react';
import { BookOpen, CheckCircle2, LifeBuoy, Send } from 'lucide-react';
import { useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';

interface KbArticle {
    id: number;
    title: string;
    slug: string;
    snippet: string;
}

export default function ServicePortal({
    portal,
    request_types,
}: {
    portal: { id: number; slug: string; name: string; description: string | null };
    request_types: { id: number; name: string; itsm_kind: string }[];
}) {
    const { t } = useTranslation();
    const [requestTypeId, setRequestTypeId] = useState(request_types[0] ? String(request_types[0].id) : '');
    const [summary, setSummary] = useState('');
    const [description, setDescription] = useState('');
    const [email, setEmail] = useState('');
    const [articles, setArticles] = useState<KbArticle[]>([]);
    const [createdKey, setCreatedKey] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);

    const runDeflection = async (q: string) => {
        setSummary(q);
        if (q.trim().length < 4) {
            setArticles([]);
            return;
        }
        const res = await fetch(`/portal/${portal.slug}/deflect`, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
            body: JSON.stringify({ query: q }),
        });
        if (res.ok) {
            const data = await res.json();
            setArticles(data.articles ?? []);
        }
    };

    const submitTicket = async () => {
        if (!summary.trim() || !email.trim()) return;
        setBusy(true);
        try {
            const res = await fetch(`/portal/${portal.slug}/tickets`, {
                method: 'POST',
                headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
                body: JSON.stringify({
                    request_type_id: requestTypeId ? Number(requestTypeId) : null,
                    summary: summary.trim(),
                    description: description.trim() || null,
                    requester_email: email.trim(),
                }),
            });
            if (res.ok) {
                const data = await res.json();
                setCreatedKey(data.ticket?.key ?? 'OK');
                setSummary('');
                setDescription('');
                setArticles([]);
            }
        } finally {
            setBusy(false);
        }
    };

    return (
        <div className="min-h-screen bg-[var(--surface-canvas)] px-4 py-10 text-[var(--text-primary)]">
            <Head title={portal.name} />
            <div className="mx-auto max-w-2xl space-y-6">
                <div className="text-center space-y-1">
                    <div className="mx-auto flex h-10 w-10 items-center justify-center rounded-full bg-[var(--accent-bg)]/15 text-[var(--accent-fg)]">
                        <LifeBuoy className="h-5 w-5" />
                    </div>
                    <h1 className="text-2xl font-bold tracking-tight">{portal.name}</h1>
                    <p className="text-sm text-[var(--text-muted)]">
                        {portal.description || t('servicePortalHub.subtitle')}
                    </p>
                </div>

                {createdKey && (
                    <div className="flex items-center gap-2 rounded-md border border-emerald-500/40 bg-emerald-500/10 px-4 py-3 text-sm">
                        <CheckCircle2 className="h-4 w-4 text-emerald-500" />
                        <span>{t('servicePortalHub.submittedBanner', { key: createdKey })}</span>
                    </div>
                )}

                <Card>
                    <CardContent className="pt-6 space-y-4">
                        {request_types.length > 0 && (
                            <Select value={requestTypeId} onValueChange={setRequestTypeId}>
                                <SelectTrigger>
                                    <SelectValue placeholder="Request type" />
                                </SelectTrigger>
                                <SelectContent>
                                    {request_types.map((rt) => (
                                        <SelectItem key={rt.id} value={String(rt.id)}>
                                            {rt.name} ({rt.itsm_kind})
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        )}
                        <Input
                            type="email"
                            value={email}
                            onChange={(e) => setEmail(e.target.value)}
                            placeholder={t('servicePortalHub.emailPlaceholder')}
                        />
                        <Input
                            value={summary}
                            onChange={(e) => runDeflection(e.target.value)}
                            placeholder={t('servicePortalHub.summaryPlaceholder')}
                        />
                        {articles.length > 0 && (
                            <div className="rounded-md border border-[var(--border-subtle)] bg-[var(--surface-subtle)] p-3 space-y-2">
                                <div className="flex items-center gap-1.5 text-xs font-semibold">
                                    <BookOpen className="h-3.5 w-3.5 text-[var(--accent-fg)]" />
                                    <span>{t('servicePortalHub.suggestedArticles')}</span>
                                </div>
                                {articles.map((art) => (
                                    <div key={art.id} className="text-xs">
                                        <div className="font-medium">{art.title}</div>
                                        <p className="text-[var(--text-muted)]">{art.snippet}</p>
                                    </div>
                                ))}
                            </div>
                        )}
                        <Textarea
                            rows={4}
                            value={description}
                            onChange={(e) => setDescription(e.target.value)}
                            placeholder="Additional details (optional)"
                        />
                        <Button disabled={busy || !summary.trim() || !email.trim()} onClick={submitTicket}>
                            <Send className="mr-1.5 h-4 w-4" />
                            {t('servicePortalHub.submitTicket')}
                        </Button>
                    </CardContent>
                </Card>

                <div className="text-center">
                    <Badge variant="outline">Compasify Service Desk</Badge>
                </div>
            </div>
        </div>
    );
}
