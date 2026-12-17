import { Head } from '@inertiajs/react';
import { Lock, Plus, ThumbsUp } from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';

interface PublicIssueDto {
    id: number;
    key: string;
    summary: string;
    status_name: string;
    priority_name: string;
    upvotes: number;
}

interface PublicReleaseDto {
    id: number;
    name: string;
    description: string | null;
    release_date: string | null;
    release_notes: string | null;
}

export default function PublicBoardPage({
    locked,
    board,
    issues: initialIssues,
    releases,
}: {
    locked: boolean;
    board: {
        slug: string;
        title: string;
        description?: string | null;
        allow_upvotes?: boolean;
        allow_intake?: boolean;
    };
    issues: PublicIssueDto[];
    releases: PublicReleaseDto[];
}) {
    const { t } = useTranslation();
    const [issues, setIssues] = useState<PublicIssueDto[]>(initialIssues);
    const [password, setPassword] = useState('');
    const [tab, setTab] = useState<'roadmap' | 'changelog'>('roadmap');
    const [intakeOpen, setIntakeOpen] = useState(false);
    const [summary, setSummary] = useState('');
    const [description, setDescription] = useState('');
    const [authorEmail, setAuthorEmail] = useState('');

    if (locked) {
        return (
            <div className="flex min-h-screen items-center justify-center bg-[var(--bg-canvas)] p-6">
                <Head title={board.title} />
                <Card className="w-full max-w-sm">
                    <CardHeader>
                        <CardTitle className="flex items-center gap-2 text-base">
                            <Lock className="h-4 w-4" />
                            <span>{t('publicBoard.lockedTitle')}</span>
                        </CardTitle>
                    </CardHeader>
                    <CardContent className="space-y-3">
                        <p className="text-xs text-[var(--text-muted)]">{t('publicBoard.lockedDesc')}</p>
                        <Input
                            type="password"
                            value={password}
                            onChange={(e) => setPassword(e.target.value)}
                            placeholder={t('publicBoard.passwordPlaceholder')}
                        />
                        <Button
                            type="button"
                            className="w-full"
                            onClick={() => {
                                window.location.href = `/public/boards/${board.slug}?password=${encodeURIComponent(password)}`;
                            }}
                        >
                            {t('publicBoard.unlockButton')}
                        </Button>
                    </CardContent>
                </Card>
            </div>
        );
    }

    const upvote = async (issue: PublicIssueDto) => {
        const res = await fetch(`/public/boards/${board.slug}/interact`, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
            body: JSON.stringify({ issue_id: issue.id, kind: 'upvote' }),
        });
        if (res.ok) {
            setIssues((prev) => prev.map((i) => (i.id === issue.id ? { ...i, upvotes: i.upvotes + 1 } : i)));
            toast.success(t('publicBoard.upvotedToast'));
        }
    };

    const submitIntake = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!summary.trim()) return;
        const res = await fetch(`/public/boards/${board.slug}/intake`, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
            body: JSON.stringify({
                summary: summary.trim(),
                description: description.trim() || null,
                author_email: authorEmail.trim() || null,
            }),
        });
        if (res.ok) {
            setIntakeOpen(false);
            setSummary('');
            setDescription('');
            setAuthorEmail('');
            toast.success(t('publicBoard.submittedToast'));
        }
    };

    return (
        <div className="min-h-screen bg-[var(--bg-canvas)] px-6 py-8">
            <Head title={board.title} />
            <div className="mx-auto max-w-4xl space-y-6">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div>
                        <h1 className="text-2xl font-bold">{board.title}</h1>
                        {board.description && <p className="text-sm text-[var(--text-muted)]">{board.description}</p>}
                    </div>
                    {board.allow_intake && (
                        <Button type="button" size="sm" onClick={() => setIntakeOpen(true)}>
                            <Plus className="h-4 w-4" />
                            <span>{t('publicBoard.submitIdea')}</span>
                        </Button>
                    )}
                </div>

                <div className="flex gap-2">
                    <Button
                        type="button"
                        size="sm"
                        variant={tab === 'roadmap' ? 'default' : 'outline'}
                        onClick={() => setTab('roadmap')}
                    >
                        {t('publicBoard.tabRoadmap')}
                    </Button>
                    <Button
                        type="button"
                        size="sm"
                        variant={tab === 'changelog' ? 'default' : 'outline'}
                        onClick={() => setTab('changelog')}
                    >
                        {t('publicBoard.tabChangelog')}
                    </Button>
                </div>

                {tab === 'roadmap' ? (
                    <div className="space-y-2.5">
                        {issues.map((iss) => (
                            <Card key={iss.id}>
                                <CardContent className="flex items-center justify-between gap-3 p-4">
                                    <div className="space-y-1">
                                        <div className="flex items-center gap-2">
                                            <span className="font-mono text-xs text-[var(--text-muted)]">
                                                {iss.key}
                                            </span>
                                            <span className="font-semibold text-sm">{iss.summary}</span>
                                        </div>
                                        <Badge variant="outline" className="text-[10px]">
                                            {iss.status_name}
                                        </Badge>
                                    </div>
                                    {board.allow_upvotes && (
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="outline"
                                            onClick={() => void upvote(iss)}
                                        >
                                            <ThumbsUp className="h-3.5 w-3.5" />
                                            <span>{iss.upvotes}</span>
                                        </Button>
                                    )}
                                </CardContent>
                            </Card>
                        ))}
                    </div>
                ) : (
                    <div className="space-y-3">
                        {releases.map((rel) => (
                            <Card key={rel.id}>
                                <CardHeader className="pb-2">
                                    <CardTitle className="flex items-center justify-between text-base">
                                        <span>{rel.name}</span>
                                        {rel.release_date && (
                                            <span className="font-mono text-xs text-[var(--text-muted)]">
                                                {rel.release_date}
                                            </span>
                                        )}
                                    </CardTitle>
                                </CardHeader>
                                <CardContent className="text-xs text-[var(--text-secondary)]">
                                    {rel.release_notes || rel.description || '—'}
                                </CardContent>
                            </Card>
                        ))}
                    </div>
                )}
            </div>

            <Dialog open={intakeOpen} onOpenChange={setIntakeOpen}>
                <DialogContent className="max-w-md">
                    <DialogHeader>
                        <DialogTitle>{t('publicBoard.submitIdeaTitle')}</DialogTitle>
                        <DialogDescription>{t('publicBoard.submitIdeaDesc')}</DialogDescription>
                    </DialogHeader>
                    <form onSubmit={(e) => void submitIntake(e)} className="space-y-3">
                        <Input
                            value={summary}
                            onChange={(e) => setSummary(e.target.value)}
                            placeholder="Summary"
                            required
                        />
                        <Textarea
                            rows={3}
                            value={description}
                            onChange={(e) => setDescription(e.target.value)}
                            placeholder="Details (optional)"
                        />
                        <Input
                            type="email"
                            value={authorEmail}
                            onChange={(e) => setAuthorEmail(e.target.value)}
                            placeholder="Your email (optional)"
                        />
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setIntakeOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit">{t('publicBoard.submitIdea')}</Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>
        </div>
    );
}
