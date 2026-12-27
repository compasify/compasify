import { CloudAlert, FileSpreadsheet, FileText, FileUp } from 'lucide-react';
import { useCallback, useEffect, useRef, useState } from 'react';
import { toast } from 'sonner';
import { ConfirmDialog } from '@/components/approvals/ConfirmDialog';
import { EmptyState } from '@/components/empty/EmptyState';
import { Button } from '@/components/ui/button';
import { Skeleton } from '@/components/ui/skeleton';
import { useTheme } from '@/hooks/useTheme';
import { useTranslation } from '@/i18n';
import { downloadCsv } from '@/lib/csv';
import { apiRequest } from '@/lib/http';
import { csvRowsOf, readCsv } from '@/lib/spreadsheet/csv';
import type { SpreadsheetEditor } from '@/lib/spreadsheet/editor';
import { type Loss, readExcel, writeExcel } from '@/lib/spreadsheet/excel';
import { isEmpty, type Workbook } from '@/lib/spreadsheet/workbook';
import { download, fileName } from '@/lib/whiteboard/export';
import type { PageDto } from '@/types/docs';
import type { PageFileAction } from './PageHeader';
import type { SyncStatus } from './PresenceSyncBar';

const SAVE_DELAY = 1500;
const RETRY_AFTER = 5000;
/** What the server takes in one save. */
const MAX_SAVED_BYTES = 20 * 1024 * 1024;
const MAX_FILE_BYTES = 20 * 1024 * 1024;

type PageState = Partial<Pick<PageDto, 'approval_status' | 'edited_after_approval' | 'updated_at'>>;
type SaveState = 'saved' | 'saving' | 'error' | 'conflict' | 'tooLarge';
const HEADER_STATUS: Record<SaveState, SyncStatus> = {
    saved: 'saved',
    saving: 'saving',
    error: 'blocked',
    conflict: 'conflict',
    tooLarge: 'blocked',
};
interface Stored {
    version: number;
    workbook_json: Workbook | null;
}

interface Props {
    pageId: number;
    title: string;
    editable: boolean;
    onSaved: (page: PageState) => void;
    /** For the page header, which shows how saving goes. */
    onStatusChange: (status: SyncStatus) => void;
    /** For the page menu, which holds import and export. */
    onFileActions: (actions: PageFileAction[]) => void;
}

/** The workbook of a spreadsheet page. One person edits it at a time: a save over a newer version is refused. */
export function DocsSpreadsheet(props: Props) {
    const { t } = useTranslation();
    const { pageId } = props;
    const [stored, setStored] = useState<Stored | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [attempt, setAttempt] = useState(0);

    useEffect(() => {
        let active = true;
        void apiRequest<Stored>(`/docs/${pageId}/spreadsheet`).then((res) => {
            if (!active) return;
            setStored(res.ok ? res.data : null);
            setError(res.ok && res.data ? null : (res.error ?? ''));
        });
        return () => {
            active = false;
        };
    }, [pageId, attempt]);

    if (stored) {
        const reload = () => {
            setStored(null);
            setAttempt(attempt + 1);
        };
        return <OpenSpreadsheet key={attempt} {...props} stored={stored} onReload={reload} />;
    }
    if (error === null) return <Skeleton className="min-h-0 w-full flex-1 rounded-none" />;
    return (
        <EmptyState
            title={t('errors.serverErrorTitle')}
            description={error}
            actionLabel={t('docs.blocked.retry')}
            onAction={() => setAttempt(attempt + 1)}
        />
    );
}

function OpenSpreadsheet({
    pageId,
    title,
    editable,
    onSaved,
    onStatusChange,
    onFileActions,
    stored,
    onReload,
}: Props & { stored: Stored; onReload: () => void }) {
    const { t, locale } = useTranslation();
    const { effectiveTheme } = useTheme();
    const dark = effectiveTheme === 'dark';
    // What the editor opens with; a new object opens it again, as after an import.
    const [shown, setShown] = useState({ workbook: stored.workbook_json, imported: false });
    const [ready, setReady] = useState(false);
    const [failed, setFailed] = useState(false);
    const [saveState, setSaveState] = useState<SaveState>('saved');
    const [working, setWorking] = useState(false);
    const [pending, setPending] = useState<{ workbook: Workbook; lost: Loss[] } | null>(null);

    const host = useRef<HTMLDivElement>(null);
    const picker = useRef<HTMLInputElement>(null);
    const editor = useRef<SpreadsheetEditor | null>(null);
    const version = useRef(stored.version);
    const savedText = useRef<string | null>(null);
    const timer = useRef<number | undefined>(undefined);
    const sending = useRef(0);
    const queue = useRef(Promise.resolve());
    const stopped = useRef(false);
    const mounted = useRef(true);
    const latest = useRef({ dark, onSaved });
    latest.current = { dark, onSaved };

    /** Reads the workbook at once, as the editor may be gone a moment later, and sends it after earlier saves. */
    const save = useCallback(() => {
        window.clearTimeout(timer.current);
        timer.current = undefined;
        if (!editor.current || stopped.current) return;
        const workbook = editor.current.read();
        const text = JSON.stringify(workbook);
        // Drawing and recalculating also count as changes of the editor, but leave the content as it was.
        if (sending.current === 0 && text === savedText.current) {
            if (mounted.current) setSaveState('saved');
            return;
        }
        if (new Blob([text]).size > MAX_SAVED_BYTES) {
            if (mounted.current) setSaveState('tooLarge');
            return;
        }
        const send = async () => {
            if (stopped.current) return;
            const res = await apiRequest<{ version: number; page: PageState }>(`/docs/${pageId}/spreadsheet`, {
                method: 'PATCH',
                body: { version: version.current, workbook_json: workbook },
            });
            if (res.ok && res.data) {
                version.current = res.data.version;
                savedText.current = text;
                if (!mounted.current) return;
                latest.current.onSaved(res.data.page);
                if (timer.current === undefined && sending.current === 1) setSaveState('saved');
                return;
            }
            stopped.current = res.status === 409;
            if (!mounted.current) return;
            setSaveState(stopped.current ? 'conflict' : 'error');
            if (!stopped.current) timer.current ??= window.setTimeout(save, RETRY_AFTER);
        };
        sending.current++;
        queue.current = queue.current.then(send).finally(() => {
            sending.current--;
        });
    }, [pageId]);

    const scheduleSave = useCallback(() => {
        if (stopped.current) return;
        if (mounted.current) setSaveState('saving');
        window.clearTimeout(timer.current);
        timer.current = window.setTimeout(save, SAVE_DELAY);
    }, [save]);

    useEffect(() => {
        const place = host.current;
        if (!place) return;
        let active = true;
        let opened: SpreadsheetEditor | null = null;
        setReady(false);
        void import('@/lib/spreadsheet/editor')
            .then(({ openEditor }) =>
                active
                    ? openEditor(place, shown.workbook, {
                          locale,
                          dark: latest.current.dark,
                          editable,
                          onChange: () => active && editable && editor.current && scheduleSave(),
                      })
                    : null,
            )
            .then((next) => {
                if (!next) return;
                if (!active) {
                    next.dispose();
                    return;
                }
                opened = next;
                editor.current = next;
                next.setDark(latest.current.dark);
                savedText.current = shown.imported ? null : JSON.stringify(next.read());
                setReady(true);
                if (shown.imported) scheduleSave();
            })
            .catch((reason: unknown) => {
                console.error(reason);
                if (active) setFailed(true);
            });
        return () => {
            active = false;
            // The last edits are read before the editor goes.
            if (editable && timer.current !== undefined) save();
            window.clearTimeout(timer.current);
            timer.current = undefined;
            editor.current = null;
            opened?.dispose();
        };
    }, [shown, editable, locale, save, scheduleSave]);

    useEffect(() => editor.current?.setDark(dark), [dark]);
    useEffect(() => onStatusChange(HEADER_STATUS[saveState]), [saveState, onStatusChange]);

    useEffect(() => {
        mounted.current = true;
        const warn = (event: BeforeUnloadEvent) => {
            if (timer.current !== undefined || sending.current > 0) event.preventDefault();
        };
        window.addEventListener('beforeunload', warn);
        return () => {
            mounted.current = false;
            window.removeEventListener('beforeunload', warn);
        };
    }, []);

    const take = ({ workbook, lost }: { workbook: Workbook; lost: Loss[] }) => {
        setPending(null);
        setShown({ workbook, imported: true });
        if (lost.length === 0) toast.success(t('docs.spreadsheet.imported'));
        else {
            const parts = lost.map((loss) => t(`docs.spreadsheet.lost.${loss}`)).join(', ');
            toast.warning(t('docs.spreadsheet.imported'), {
                description: t('docs.spreadsheet.lostParts', { parts }),
                duration: 15_000,
            });
        }
    };

    const readFile = async (file: File) => {
        if (file.size > MAX_FILE_BYTES) {
            toast.error(t('docs.spreadsheet.fileTooLarge'));
            return;
        }
        setWorking(true);
        try {
            const isCsv = /\.(csv|tsv|txt)$/i.test(file.name);
            const read = isCsv
                ? { workbook: readCsv(await file.text(), file.name.replace(/\.[^.]+$/, '')), lost: [] }
                : await readExcel(await file.arrayBuffer(), locale === 'vi' ? 'dd/mm/yyyy' : 'm/d/yyyy');
            if (editor.current && !isEmpty(editor.current.read())) setPending(read);
            else take(read);
        } catch (reason) {
            console.error(reason);
            toast.error(t('docs.spreadsheet.unreadable', { name: file.name }));
        } finally {
            setWorking(false);
        }
    };

    const exportExcel = async () => {
        if (!editor.current) return;
        setWorking(true);
        try {
            const { read, formulaAt } = editor.current;
            download(await writeExcel(read(), formulaAt), fileName(title, 'xlsx'));
        } catch (reason) {
            console.error(reason);
            toast.error(t('docs.spreadsheet.exportFailed'));
        } finally {
            setWorking(false);
        }
    };

    const exportCsv = () => {
        if (!editor.current) return;
        const { read, activeSheetId, displayAt } = editor.current;
        const { sheets, styles } = read();
        const id = activeSheetId() ?? '';
        const sheet = sheets[id];
        if (!sheet) return;
        const rows = csvRowsOf(sheet, styles, (row, column) => displayAt(id, row, column));
        downloadCsv(fileName(`${title} - ${sheet.name ?? ''}`, 'csv'), rows);
    };

    const files = useRef({ exportExcel, exportCsv });
    files.current = { exportExcel, exportCsv };
    useEffect(() => {
        const disabled = !ready || working;
        const actions: PageFileAction[] = [
            {
                key: 'excel',
                label: t('docs.spreadsheet.excel'),
                icon: FileSpreadsheet,
                disabled,
                isExport: true,
                onSelect: () => void files.current.exportExcel(),
            },
            {
                key: 'csv',
                label: t('docs.spreadsheet.csv'),
                icon: FileText,
                disabled,
                isExport: true,
                onSelect: () => files.current.exportCsv(),
            },
        ];
        if (editable)
            actions.unshift({
                key: 'import',
                label: t('docs.spreadsheet.import'),
                icon: FileUp,
                disabled,
                onSelect: () => picker.current?.click(),
            });
        onFileActions(actions);
        return () => onFileActions([]);
    }, [ready, working, editable, onFileActions, t]);

    return (
        <div className="flex min-h-0 flex-1 flex-col" data-testid="docs-spreadsheet">
            {(saveState === 'error' || saveState === 'tooLarge') && (
                <div
                    role="alert"
                    className="flex shrink-0 items-center gap-2 border-b border-[var(--border-default)] bg-[var(--danger-bg)] px-3 py-2 text-sm text-[var(--danger-fg)]"
                    data-testid="spreadsheet-status"
                >
                    <CloudAlert className="h-4 w-4 shrink-0" />
                    {t(`docs.spreadsheet.state.${saveState}`)}
                </div>
            )}
            {saveState === 'conflict' && (
                <div
                    role="alert"
                    className="flex shrink-0 flex-wrap items-center gap-2 border-b border-[var(--border-default)] bg-[var(--warning-bg)] px-3 py-2 text-sm text-[var(--warning-fg)]"
                >
                    <CloudAlert className="h-4 w-4 shrink-0" />
                    <span className="min-w-0 flex-1">{t('docs.spreadsheet.conflict')}</span>
                    <Button type="button" variant="outline" size="sm" onClick={() => void exportExcel()}>
                        {t('docs.spreadsheet.keepCopy')}
                    </Button>
                    <Button type="button" size="sm" onClick={onReload}>
                        {t('docs.spreadsheet.openNewer')}
                    </Button>
                </div>
            )}
            <div className="relative min-h-0 flex-1">
                <div ref={host} className="absolute inset-0" />
                {failed ? (
                    <div className="absolute inset-0 bg-[var(--bg-elevated)]">
                        <EmptyState
                            title={t('errors.serverErrorTitle')}
                            description={t('docs.spreadsheet.openFailed')}
                        />
                    </div>
                ) : (
                    !ready && <Skeleton className="absolute inset-0 rounded-none" />
                )}
            </div>
            <input
                ref={picker}
                type="file"
                accept=".xlsx,.xlsm,.csv,.tsv"
                className="hidden"
                data-testid="spreadsheet-file"
                onChange={(event) => {
                    const file = event.target.files?.[0];
                    event.target.value = '';
                    if (file) void readFile(file);
                }}
            />
            <ConfirmDialog
                open={pending !== null}
                onOpenChange={(open) => !open && setPending(null)}
                title={t('docs.spreadsheet.replaceTitle')}
                description={t('docs.spreadsheet.replaceDesc')}
                confirmLabel={t('docs.spreadsheet.replace')}
                cancelLabel={t('common.cancel')}
                destructive
                onConfirm={() => pending && take(pending)}
            />
        </div>
    );
}
