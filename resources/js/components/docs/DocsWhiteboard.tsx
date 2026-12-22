import { ListTodo, Plus, Trash2 } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { Combobox } from '@/components/ui/combobox';
import { useTranslation } from '@/i18n';
import { docsRequest } from '@/lib/docsApi';
import type { Project } from '@/types/org';

const COLORS = {
    yellow: 'border-amber-400/60 bg-amber-100 text-amber-950 dark:bg-amber-950 dark:text-amber-100',
    blue: 'border-sky-400/60 bg-sky-100 text-sky-950 dark:bg-sky-950 dark:text-sky-100',
    green: 'border-emerald-400/60 bg-emerald-100 text-emerald-950 dark:bg-emerald-950 dark:text-emerald-100',
    pink: 'border-pink-400/60 bg-pink-100 text-pink-950 dark:bg-pink-950 dark:text-pink-100',
};
type Color = keyof typeof COLORS;

export interface StickyNote {
    id: string;
    text: string;
    color: Color;
    x: number;
    y: number;
    issue_key?: string;
}

const NOTE_WIDTH = 200;
const NOTE_HEIGHT = 150;
const BOARD_MAX = 4000;

/** Keeps a dragged note on the board. */
export function clampPosition(value: number): number {
    return Math.round(Math.min(Math.max(value, 0), BOARD_MAX));
}

/** A free-form board of notes kept with a docs page. */
export function DocsWhiteboard({
    pageId,
    notes: saved,
    editable,
    defaultProjectId,
    onSave,
}: {
    pageId: number;
    notes: StickyNote[];
    editable: boolean;
    defaultProjectId: number | null;
    onSave: (notes: StickyNote[]) => void;
}) {
    const { t } = useTranslation();
    const [notes, setNotes] = useState(saved);
    const [projects, setProjects] = useState<Project[]>([]);
    const [projectId, setProjectId] = useState('');
    const drag = useRef<{ id: string; dx: number; dy: number } | null>(null);
    // Keystrokes and drags change the board before it is saved.
    const latest = useRef(saved);

    useEffect(() => {
        setNotes(saved);
        latest.current = saved;
    }, [saved]);

    useEffect(() => {
        if (!editable) return;
        void docsRequest<{ projects: Project[] }>('GET', '/issues/create-meta').then((res) => {
            if (!res.ok || !res.data) return;
            setProjects(res.data.projects);
            const project = res.data.projects.find((p) => p.id === defaultProjectId) ?? res.data.projects[0];
            if (project) setProjectId(String(project.id));
        });
    }, [editable, defaultProjectId]);

    const change = (next: StickyNote[], save = true) => {
        latest.current = next;
        setNotes(next);
        if (save) onSave(next);
    };
    const patch = (id: string, values: Partial<StickyNote>, save = true) =>
        change(
            latest.current.map((note) => (note.id === id ? { ...note, ...values } : note)),
            save,
        );

    const add = () => {
        const i = latest.current.length;
        change([
            ...latest.current,
            {
                id: `note-${Date.now().toString(36)}`,
                text: '',
                color: 'yellow',
                x: 24 + (i % 4) * (NOTE_WIDTH + 16),
                y: 24 + Math.floor(i / 4) * (NOTE_HEIGHT + 16),
            },
        ]);
    };

    const toIssue = async (note: StickyNote) => {
        const res = await docsRequest<{ issue_key: string }>('POST', `/docs/${pageId}/convert-to-issue`, {
            project_id: Number(projectId),
            summary: note.text.split('\n')[0].slice(0, 200),
        });
        if (!res.ok || !res.data) {
            toast.error(res.message ?? t('docs.errors.generic'));
            return;
        }
        patch(note.id, { issue_key: res.data.issue_key });
        toast.success(t('docs.convert.created', { key: res.data.issue_key }));
    };

    const width = Math.max(720, ...notes.map((n) => n.x + NOTE_WIDTH + 24));
    const height = Math.max(420, ...notes.map((n) => n.y + NOTE_HEIGHT + 24));

    return (
        <div className="space-y-2" data-testid="docs-whiteboard">
            {editable && (
                <div className="flex flex-wrap items-center gap-2">
                    <Button type="button" size="sm" className="gap-1" onClick={add} data-testid="whiteboard-add">
                        <Plus className="size-3.5" />
                        {t('docs.whiteboard.add')}
                    </Button>
                    <span className="text-xs text-[var(--text-muted)]">{t('docs.whiteboard.hint')}</span>
                    {projects.length > 0 && (
                        <div className="ml-auto w-56">
                            <Combobox
                                options={projects.map((p) => ({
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
                </div>
            )}
            <div className="max-h-[70dvh] overflow-auto rounded-lg border border-[var(--border-default)] bg-[var(--bg-subtle)]">
                <div className="relative" style={{ width, height }}>
                    {notes.map((note) => (
                        <div
                            key={note.id}
                            className={`absolute flex flex-col rounded-md border shadow-sm ${COLORS[note.color] ?? COLORS.yellow}`}
                            style={{ left: note.x, top: note.y, width: NOTE_WIDTH, height: NOTE_HEIGHT }}
                        >
                            <div
                                className={`flex h-7 shrink-0 touch-none items-center gap-1 px-1.5 ${editable ? 'cursor-grab' : ''}`}
                                onPointerDown={(e) => {
                                    if (!editable || (e.target as HTMLElement).closest('button')) return;
                                    e.currentTarget.setPointerCapture(e.pointerId);
                                    drag.current = { id: note.id, dx: e.clientX - note.x, dy: e.clientY - note.y };
                                }}
                                onPointerMove={(e) => {
                                    if (drag.current?.id !== note.id) return;
                                    patch(
                                        note.id,
                                        {
                                            x: clampPosition(e.clientX - drag.current.dx),
                                            y: clampPosition(e.clientY - drag.current.dy),
                                        },
                                        false,
                                    );
                                }}
                                onPointerUp={() => {
                                    if (drag.current?.id !== note.id) return;
                                    drag.current = null;
                                    onSave(latest.current);
                                }}
                            >
                                {editable &&
                                    (Object.keys(COLORS) as Color[]).map((color) => (
                                        <button
                                            key={color}
                                            type="button"
                                            aria-label={t(`docs.whiteboard.${color}`)}
                                            aria-pressed={note.color === color}
                                            className={`size-3 cursor-pointer rounded-full border ${COLORS[color]} ${note.color === color ? 'ring-1 ring-current' : ''}`}
                                            onClick={() => patch(note.id, { color })}
                                        />
                                    ))}
                                <span className="ml-auto" />
                                {note.issue_key ? (
                                    <a
                                        href={`/browse/${note.issue_key}`}
                                        className="font-mono text-[11px] font-semibold underline"
                                    >
                                        {note.issue_key}
                                    </a>
                                ) : (
                                    editable &&
                                    projectId &&
                                    note.text.trim() && (
                                        <button
                                            type="button"
                                            className="cursor-pointer"
                                            title={t('docs.whiteboard.toIssue')}
                                            aria-label={t('docs.whiteboard.toIssue')}
                                            onClick={() => void toIssue(note)}
                                        >
                                            <ListTodo className="size-3.5" />
                                        </button>
                                    )
                                )}
                                {editable && (
                                    <button
                                        type="button"
                                        className="cursor-pointer"
                                        aria-label={t('common.delete')}
                                        onClick={() => change(latest.current.filter((n) => n.id !== note.id))}
                                    >
                                        <Trash2 className="size-3.5" />
                                    </button>
                                )}
                            </div>
                            <textarea
                                className="min-h-0 w-full flex-1 resize-none bg-transparent px-2 pb-2 text-xs outline-none"
                                value={note.text}
                                readOnly={!editable}
                                maxLength={500}
                                aria-label={t('docs.whiteboard.note')}
                                placeholder={t('docs.whiteboard.note')}
                                onChange={(e) => patch(note.id, { text: e.target.value }, false)}
                                onBlur={() => editable && onSave(latest.current)}
                            />
                        </div>
                    ))}
                </div>
            </div>
        </div>
    );
}
