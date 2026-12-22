import { Loader2, Mic, Square, WandSparkles } from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { Combobox } from '@/components/ui/combobox';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Textarea } from '@/components/ui/textarea';
import { getSpeechRecognitionCtor } from '@/components/editor/EditorAssistControls';
import { useTranslation } from '@/i18n';
import { docsRequest } from '@/lib/docsApi';
import { actionItems, withIssueKeys } from '@/lib/meetingNotes';
import { defaultIssueType, issueTypesForProject } from '@/lib/project-issue-types';
import type { IssueTypeDto } from '@/types/issue';
import type { Project } from '@/types/org';

/** The server refuses longer transcripts. */
const TRANSCRIPT_LIMIT = 12_000;

/** Turns what was said in a meeting into notes, and its tasks into issues. */
export function MeetingNotesDialog({
    open,
    onOpenChange,
    pageId,
    spaceId,
    defaultProjectId,
    onInsert,
}: {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    pageId: number;
    spaceId?: number;
    defaultProjectId: number | null;
    onInsert: (markdown: string) => void;
}) {
    const { t, locale } = useTranslation();
    const [transcript, setTranscript] = useState('');
    const [notes, setNotes] = useState('');
    const [busy, setBusy] = useState(false);
    const [recording, setRecording] = useState(false);
    const recognition = useRef<{ stop: () => void } | null>(null);
    const [meta, setMeta] = useState<{ projects: Project[]; issueTypes: IssueTypeDto[] } | null>(null);
    const [projectId, setProjectId] = useState('');
    const [skipped, setSkipped] = useState<Set<number>>(new Set());
    const items = useMemo(() => actionItems(notes), [notes]);
    const chosen = items.filter((item) => !skipped.has(item.line));
    const SpeechRecognition = getSpeechRecognitionCtor();

    useEffect(() => {
        if (!open) {
            recognition.current?.stop();
            return;
        }
        if (meta) return;
        void docsRequest<{ projects: Project[]; issueTypes: IssueTypeDto[] }>('GET', '/issues/create-meta').then(
            (res) => {
                if (!res.ok || !res.data) return;
                setMeta(res.data);
                const project = res.data.projects.find((p) => p.id === defaultProjectId) ?? res.data.projects[0];
                if (project) setProjectId(String(project.id));
            },
        );
    }, [open, meta, defaultProjectId]);

    const record = () => {
        if (recording) {
            recognition.current?.stop();
            return;
        }
        if (!SpeechRecognition) return;
        const session = new SpeechRecognition();
        session.continuous = true;
        session.interimResults = false;
        session.lang = locale === 'vi' ? 'vi-VN' : 'en-US';
        session.onresult = (event) => {
            let said = '';
            for (let i = event.resultIndex; i < event.results.length; i += 1) {
                if (event.results[i].isFinal) said += event.results[i][0].transcript;
            }
            if (said) setTranscript((prev) => `${prev}${prev ? '\n' : ''}${said.trim()}`);
        };
        session.onerror = () => toast.error(t('docs.meeting.recordFailed'));
        session.onend = () => setRecording(false);
        recognition.current = session;
        session.start();
        setRecording(true);
    };

    const generate = async () => {
        setBusy(true);
        const res = await docsRequest<{ markdown: string }>('POST', '/docs/ai/rewrite', {
            text: transcript,
            action: 'meeting_notes',
            space_id: spaceId,
        });
        setBusy(false);
        if (res.ok && res.data?.markdown?.trim()) {
            setNotes(res.data.markdown.trim());
            setSkipped(new Set());
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const insert = async (createIssues: boolean) => {
        setBusy(true);
        const keys = new Map<number, string>();
        if (createIssues && meta && projectId) {
            const type = defaultIssueType(issueTypesForProject(meta.projects, meta.issueTypes, projectId));
            for (const item of chosen) {
                const res = await docsRequest<{ issue_key: string }>('POST', `/docs/${pageId}/convert-to-issue`, {
                    project_id: Number(projectId),
                    issue_type_id: type?.id,
                    summary: item.text.slice(0, 200),
                });
                if (!res.ok || !res.data) {
                    toast.error(res.message ?? t('docs.errors.generic'));
                    break;
                }
                keys.set(item.line, res.data.issue_key);
            }
        }
        setBusy(false);
        onInsert(withIssueKeys(notes, keys));
        if (keys.size > 0) toast.success(t('docs.meeting.created', { count: keys.size }));
        setNotes('');
        setTranscript('');
        onOpenChange(false);
    };

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="max-h-[85dvh] max-w-2xl overflow-y-auto" data-testid="meeting-notes-dialog">
                <DialogHeader>
                    <DialogTitle>{t('docs.meeting.title')}</DialogTitle>
                    <DialogDescription>{t('docs.meeting.description')}</DialogDescription>
                </DialogHeader>
                {notes === '' ? (
                    <div className="space-y-2">
                        <Textarea
                            rows={10}
                            maxLength={TRANSCRIPT_LIMIT}
                            value={transcript}
                            onChange={(e) => setTranscript(e.target.value)}
                            placeholder={t('docs.meeting.placeholder')}
                            data-testid="meeting-transcript"
                        />
                        <div className="flex items-center justify-between gap-2">
                            {SpeechRecognition ? (
                                <Button type="button" variant="outline" size="sm" className="gap-1" onClick={record}>
                                    {recording ? <Square className="size-3.5" /> : <Mic className="size-3.5" />}
                                    {recording ? t('docs.meeting.stop') : t('docs.meeting.record')}
                                </Button>
                            ) : (
                                <span />
                            )}
                            <Button
                                type="button"
                                size="sm"
                                className="gap-1"
                                disabled={busy || recording || !transcript.trim()}
                                onClick={() => void generate()}
                                data-testid="meeting-generate"
                            >
                                {busy ? (
                                    <Loader2 className="size-3.5 animate-spin" />
                                ) : (
                                    <WandSparkles className="size-3.5" />
                                )}
                                {t('docs.meeting.generate')}
                            </Button>
                        </div>
                    </div>
                ) : (
                    <div className="space-y-3">
                        <Textarea
                            rows={12}
                            value={notes}
                            onChange={(e) => {
                                setNotes(e.target.value);
                                setSkipped(new Set());
                            }}
                            data-testid="meeting-notes"
                        />
                        {items.length > 0 && meta && meta.projects.length > 0 && (
                            <div className="space-y-2 rounded-md border border-[var(--border-subtle)] p-2.5 text-xs">
                                <p className="font-semibold">{t('docs.meeting.tasks')}</p>
                                {items.map((item) => (
                                    <label key={item.line} className="flex cursor-pointer items-start gap-2">
                                        <input
                                            type="checkbox"
                                            className="mt-0.5 accent-[var(--accent-primary)]"
                                            checked={!skipped.has(item.line)}
                                            onChange={(e) => {
                                                const next = new Set(skipped);
                                                if (e.target.checked) next.delete(item.line);
                                                else next.add(item.line);
                                                setSkipped(next);
                                            }}
                                        />
                                        <span>{item.text}</span>
                                    </label>
                                ))}
                                <Combobox
                                    options={meta.projects.map((p) => ({
                                        value: String(p.id),
                                        label: `${p.name} (${p.key})`,
                                        keywords: p.key,
                                    }))}
                                    value={projectId}
                                    onValueChange={setProjectId}
                                    placeholder={t('docs.convert.project')}
                                    searchPlaceholder={t('common.search')}
                                    emptyText={t('common.noResults')}
                                />
                            </div>
                        )}
                        <div className="flex flex-wrap justify-end gap-2">
                            <Button type="button" variant="ghost" size="sm" onClick={() => setNotes('')}>
                                {t('docs.meeting.back')}
                            </Button>
                            <Button
                                type="button"
                                variant="outline"
                                size="sm"
                                disabled={busy}
                                onClick={() => void insert(false)}
                                data-testid="meeting-insert"
                            >
                                {t('docs.meeting.insert')}
                            </Button>
                            {chosen.length > 0 && projectId && (
                                <Button
                                    type="button"
                                    size="sm"
                                    className="gap-1"
                                    disabled={busy}
                                    onClick={() => void insert(true)}
                                    data-testid="meeting-create-issues"
                                >
                                    {busy && <Loader2 className="size-3.5 animate-spin" />}
                                    {t('docs.meeting.insertAndCreate', { count: chosen.length })}
                                </Button>
                            )}
                        </div>
                    </div>
                )}
            </DialogContent>
        </Dialog>
    );
}
