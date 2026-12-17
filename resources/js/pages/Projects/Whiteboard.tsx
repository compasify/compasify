import { Head, router } from '@inertiajs/react';
import { ArrowUpRight, PenTool, Plus, StickyNote } from 'lucide-react';
import { useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import { buildJsonHeaders } from '@/lib/http';

interface StickyElement {
    id: string;
    type: string;
    x: number;
    y: number;
    text: string;
    linked_issue_id?: number;
    issue_key?: string;
}

interface WhiteboardDto {
    id: number;
    title: string;
    version: number;
    elements_json: StickyElement[];
}

export default function Whiteboard({
    project,
    whiteboards,
}: {
    project: { id: number; key: string; name: string };
    whiteboards: WhiteboardDto[];
}) {
    const { t } = useTranslation();
    const [boardTitle, setBoardTitle] = useState('');
    const [stickyText, setStickyText] = useState('');
    const [activeId, setActiveId] = useState<number | null>(whiteboards[0]?.id ?? null);
    const [busy, setBusy] = useState(false);

    const activeBoard = whiteboards.find((w) => w.id === activeId) ?? whiteboards[0] ?? null;

    const createBoard = async () => {
        if (!boardTitle.trim()) return;
        setBusy(true);
        try {
            const res = await fetch(`/projects/${project.id}/whiteboards`, {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify({ title: boardTitle.trim(), elements_json: [] }),
            });
            if (res.ok) {
                const data = await res.json();
                setActiveId(data.whiteboard.id);
                setBoardTitle('');
                router.reload({ only: ['whiteboards'] });
            }
        } finally {
            setBusy(false);
        }
    };

    const addSticky = async () => {
        if (!activeBoard || !stickyText.trim()) return;
        setBusy(true);
        try {
            const existing = Array.isArray(activeBoard.elements_json) ? activeBoard.elements_json : [];
            const nextEl: StickyElement = {
                id: `sticky-${Date.now()}`,
                type: 'sticky',
                x: 40 + (existing.length % 4) * 220,
                y: 40 + Math.floor(existing.length / 4) * 160,
                text: stickyText.trim(),
            };
            const res = await fetch(`/whiteboards/${activeBoard.id}`, {
                method: 'PATCH',
                headers: buildJsonHeaders(),
                body: JSON.stringify({ elements_json: [...existing, nextEl] }),
            });
            if (res.ok) {
                setStickyText('');
                router.reload({ only: ['whiteboards'] });
            }
        } finally {
            setBusy(false);
        }
    };

    const convertSticky = async (el: StickyElement) => {
        if (!activeBoard) return;
        setBusy(true);
        try {
            const res = await fetch(`/whiteboards/${activeBoard.id}/sticky-to-issue`, {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify({ sticky_id: el.id, text: el.text }),
            });
            if (res.ok) {
                router.reload({ only: ['whiteboards'] });
            }
        } finally {
            setBusy(false);
        }
    };

    return (
        <AppShell>
            <Head title={`${project.name} · ${t('whiteboardHub.title')}`} />
            <div className="space-y-6">
                <div className="flex flex-wrap items-center justify-between gap-4">
                    <div>
                        <h1 className="flex items-center gap-2 text-2xl font-bold tracking-tight">
                            <PenTool className="h-5 w-5 text-[var(--accent-fg)]" />
                            <span>
                                {project.key} · {t('whiteboardHub.title')}
                            </span>
                        </h1>
                        <p className="text-sm text-[var(--text-muted)]">{t('whiteboardHub.subtitle')}</p>
                    </div>
                    <div className="flex gap-2">
                        <Input
                            value={boardTitle}
                            onChange={(e) => setBoardTitle(e.target.value)}
                            placeholder={t('whiteboardHub.boardTitlePlaceholder')}
                            className="w-52"
                        />
                        <Button disabled={busy || !boardTitle.trim()} onClick={createBoard}>
                            <Plus className="mr-1 h-4 w-4" />
                            {t('whiteboardHub.newBoard')}
                        </Button>
                    </div>
                </div>

                {activeBoard && (
                    <Card>
                        <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-3">
                            <CardTitle className="text-base">
                                {activeBoard.title} <Badge variant="outline">v{activeBoard.version}</Badge>
                            </CardTitle>
                            <div className="flex gap-2">
                                <Input
                                    value={stickyText}
                                    onChange={(e) => setStickyText(e.target.value)}
                                    placeholder={t('whiteboardHub.stickyPlaceholder')}
                                    className="w-64"
                                />
                                <Button size="sm" disabled={busy || !stickyText.trim()} onClick={addSticky}>
                                    <StickyNote className="mr-1 h-4 w-4" />
                                    {t('whiteboardHub.addSticky')}
                                </Button>
                            </div>
                        </CardHeader>
                        <CardContent>
                            <div className="grid gap-4 rounded-lg border border-dashed border-[var(--border-subtle)] bg-[var(--surface-subtle)] p-6 sm:grid-cols-2 lg:grid-cols-4 min-h-[340px]">
                                {(activeBoard.elements_json ?? []).map((el) => (
                                    <div
                                        key={el.id}
                                        className="flex flex-col justify-between rounded-md border border-amber-400/50 bg-amber-100/70 p-3 text-sm text-amber-950 shadow-sm dark:bg-amber-950/40 dark:text-amber-100"
                                    >
                                        <p className="font-medium">{el.text}</p>
                                        <div className="mt-3 flex items-center justify-between">
                                            {el.issue_key ? (
                                                <Badge variant="default">{el.issue_key}</Badge>
                                            ) : (
                                                <Button
                                                    size="sm"
                                                    variant="outline"
                                                    disabled={busy}
                                                    onClick={() => convertSticky(el)}
                                                >
                                                    <ArrowUpRight className="mr-1 h-3.5 w-3.5" />
                                                    {t('whiteboardHub.convertSticky')}
                                                </Button>
                                            )}
                                        </div>
                                    </div>
                                ))}
                            </div>
                        </CardContent>
                    </Card>
                )}
            </div>
        </AppShell>
    );
}
