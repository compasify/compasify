import { router } from '@inertiajs/react';
import { useMemo, useState } from 'react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { buildJsonHeaders } from '@/lib/http';

interface Props {
    projectId: number;
    scheduleDocument: string;
    today: string;
    canImport: boolean;
    canAnalyzeCosts?: boolean;
    baselineSlots?: number[];
}
interface Task {
    uid: number;
    name: string;
}
interface Preview {
    document: string;
    format: string;
    diagnostics: number;
    xsd_validated: boolean;
    warning_count: number;
    warnings: {
        code: string;
        id?: number | null;
        predecessor?: number;
        successor?: number;
        kind?: string;
        page?: number | null;
        count?: number;
        field?: string;
        read?: string;
        computed?: string;
    }[];
    rows: (Task & {
        start: string | null;
        finish: string | null;
        critical: boolean;
        links: number;
    })[];
}
interface EvmReport {
    status: string;
    curve: { date: string; pv: number; ev: number | null; ac: number | null }[];
    bac: number;
    pv: number;
    ev: number;
    ac: number;
    cv: number;
    sv: number;
    spi: number | null;
    cpi: number | null;
    eac: number | null;
    etc: number | null;
    vac: number | null;
    tcpi_bac: number | null;
}
interface ProjectEvmDiagnostics {
    baseline_slot: number;
    status_date: string;
    leaf_count: number;
    baselined_count: number;
    unbaselined_count: number;
    priced_count: number;
    unpriced_count: number;
    excluded_summary_count: number;
}
interface ProjectEvmResponse {
    evm: EvmReport | null;
    diagnostics: ProjectEvmDiagnostics;
}
interface Analysis {
    evm: null | EvmReport;
    risk: null | {
        p10: number;
        p50: number;
        p80: number;
        p90: number;
        histogram: { from: number; through: number; count: number }[];
        tornado: { uid: number; correlation: number; criticality: number }[];
    };
}

const field = 'rounded border border-[var(--border-default)] bg-[var(--bg-elevated)] p-1';
const hours = (tenths: number) => (tenths / 600).toFixed(2);

function save(blob: Blob, extension: string) {
    const a = document.createElement('a');
    a.href = URL.createObjectURL(blob);
    a.download = `schedule.${extension}`;
    a.click();
    setTimeout(() => URL.revokeObjectURL(a.href), 30000);
}

async function request(projectId: number, payload: Record<string, unknown>) {
    const response = await fetch(`/projects/${projectId}/schedule-exchange`, {
        method: 'POST',
        headers: buildJsonHeaders(),
        body: JSON.stringify(payload),
        redirect: 'error',
    });
    if (!response.ok) {
        const body = await response.json().catch(() => null);
        throw new Error(
            body?.errors?.document?.[0] ?? body?.errors?.status?.[0] ?? body?.message ?? response.statusText,
        );
    }
    return response;
}

export function ScheduleExchange(props: Props) {
    const { t } = useTranslation();
    const [opened, setOpened] = useState(false);
    return (
        <details
            className="min-w-0 rounded-md border border-[var(--border-default)] p-3 text-sm"
            onToggle={(event) => {
                if (event.currentTarget.open) setOpened(true);
            }}
        >
            <summary className="cursor-pointer font-medium">{t('planning.exchange.title')} · EVM · PERT</summary>
            {opened && <Panel key={props.projectId} {...props} />}
        </details>
    );
}

function Panel({ projectId, scheduleDocument, today, canImport, canAnalyzeCosts = false, baselineSlots = [] }: Props) {
    const { t } = useTranslation();
    const [preview, setPreview] = useState<Preview>();
    const [uploadedPayload, setUploadedPayload] = useState<{
        format: string;
        document: string;
        filename: string;
    } | null>(null);
    const [importBaselines, setImportBaselines] = useState(true);
    const [importCalendar, setImportCalendar] = useState(true);
    const [importReport, setImportReport] = useState<{
        issuesCreated: number;
        linksCreated: number;
        linksSkipped: number;
        baselinesCaptured: number;
        calendarHolidaysImported: number;
        unmappedResources: string[];
        createdIssueKeys: string[];
    } | null>(null);
    const [strict, setStrict] = useState(false);
    const [pdfOrder, setPdfOrder] = useState<'day' | 'month'>(
        t('planning.exchange.defaultPdfDateOrder') === 'day' ? 'day' : 'month',
    );
    const [baselineSlot, setBaselineSlot] = useState('0');
    const [evmStatusDate, setEvmStatusDate] = useState(today);
    const [projectEvm, setProjectEvm] = useState<ProjectEvmResponse | null>(null);
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState('');
    const source = preview?.document ?? scheduleDocument;
    const tasks: Task[] = useMemo(() => JSON.parse(source).tasks ?? [], [source]);

    async function run(action: () => Promise<void>) {
        setBusy(true);
        setError('');
        try {
            await action();
        } catch (e) {
            setError(String(e));
        } finally {
            setBusy(false);
        }
    }

    async function upload(form: FormData) {
        const file = form.get('file');
        if (!(file instanceof File) || !file.size || file.size > 3_000_000) {
            throw new Error(t('planning.exchange.filePrompt'));
        }
        const bytes = new Uint8Array(await file.arrayBuffer());
        let data = '';
        for (let i = 0; i < bytes.length; i += 8192) data += String.fromCharCode(...bytes.subarray(i, i + 8192));
        const format = file.name.split('.').pop()?.toLowerCase() ?? '';
        const b64 = btoa(data);
        const response = await request(projectId, {
            operation: 'import',
            format,
            strict: strict && format === 'xml',
            document: b64,
            day_first: pdfOrder === 'day',
        });
        setUploadedPayload({ format, document: b64, filename: file.name });
        setImportReport(null);
        setPreview(await response.json());
    }

    async function commitImportToProject() {
        if (!uploadedPayload) return;
        const response = await fetch(`/projects/${projectId}/schedule-imports`, {
            method: 'POST',
            headers: buildJsonHeaders(),
            body: JSON.stringify({
                format: uploadedPayload.format,
                document: uploadedPayload.document,
                filename: uploadedPayload.filename,
                day_first: pdfOrder === 'day',
                strict: strict && uploadedPayload.format === 'xml',
                import_baselines: importBaselines,
                import_calendar: importCalendar,
            }),
        });
        const body = await response.json().catch(() => null);
        if (!response.ok) {
            throw new Error(body?.errors?.document?.[0] ?? body?.message ?? response.statusText);
        }
        const report = body?.report;
        if (report) {
            setImportReport(report);
            toast.success(
                t('planning.commitImportSuccess', {
                    issues: report.issuesCreated ?? 0,
                    links: report.linksCreated ?? 0,
                }),
            );
            router.reload({ only: ['schedule'] });
        }
    }

    async function calculateProjectEvm() {
        const response = await request(projectId, {
            operation: 'project_evm',
            baseline_slot: Number(baselineSlot),
            status: evmStatusDate,
            document: '',
        });
        setProjectEvm(await response.json());
    }

    return (
        <fieldset disabled={busy} className="mt-3 min-w-0 space-y-3" aria-busy={busy}>
            <label className="flex items-center gap-2">
                <input type="checkbox" checked={strict} onChange={(e) => setStrict(e.target.checked)} />
                {t('planning.exchange.strictXsd')}
            </label>
            <p className="text-xs text-[var(--text-secondary)]">{t('planning.exchange.strictXsdHint')}</p>
            {canImport && (
                <form
                    className="flex flex-wrap items-center gap-2"
                    onSubmit={(e) => {
                        e.preventDefault();
                        const data = new FormData(e.currentTarget);
                        void run(() => upload(data));
                    }}
                >
                    <label>
                        {t('planning.exchange.fileLabel')}{' '}
                        <input required type="file" name="file" accept=".mpp,.mpt,.xml,.xer,.pdf" />
                    </label>
                    <div className="flex items-center gap-1.5">
                        <span id="exchange-pdf-order-label">PDF</span>
                        <Select value={pdfOrder} onValueChange={(v) => setPdfOrder(v as 'day' | 'month')}>
                            <SelectTrigger
                                aria-labelledby="exchange-pdf-order-label"
                                aria-label={t('planning.exchange.pdfDateOrder')}
                                className="h-8 w-24 text-xs"
                            >
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                <SelectItem value="day">DD/MM</SelectItem>
                                <SelectItem value="month">MM/DD</SelectItem>
                            </SelectContent>
                        </Select>
                    </div>
                    <Button size="sm" type="submit">
                        {t('planning.exchange.previewFile')}
                    </Button>
                </form>
            )}
            {preview && (
                <>
                    <p role="status">
                        {t('planning.exchange.previewBanner')}{' '}
                        {t('planning.exchange.tasksCount', { n: preview.rows.length })} ·{' '}
                        {t('planning.exchange.diagnosticsCount', { n: preview.diagnostics })}
                        {preview.xsd_validated && ` · ${t('planning.exchange.xsdValidated')}`}
                    </p>
                    {preview.warning_count > 0 && (
                        <details className="max-h-40 overflow-auto text-xs">
                            <summary className="cursor-pointer font-medium">
                                {t('planning.exchange.conversionDiagnostics', {
                                    format: preview.format.toUpperCase(),
                                    count: preview.warning_count,
                                })}
                                {preview.warning_count > preview.warnings.length &&
                                    ` ${t('planning.exchange.firstFifty')}`}
                            </summary>
                            <ul className="list-inside list-disc">
                                {preview.warnings.map((warning, i) => (
                                    <li key={i}>
                                        {warning.code.replaceAll('_', ' ')}
                                        {warning.id != null && ` · ID ${warning.id}`}
                                        {warning.page != null && ` · ${t('planning.exchange.page')} ${warning.page}`}
                                        {warning.count !== undefined && ` · ×${warning.count}`}
                                        {warning.field && ` · ${warning.field}`}
                                        {warning.read && ` · ${warning.read} → ${warning.computed}`}
                                        {warning.kind && ` · ${warning.kind}`}
                                        {warning.predecessor !== undefined &&
                                            ` · ${warning.predecessor} → ${warning.successor}`}
                                    </li>
                                ))}
                            </ul>
                        </details>
                    )}
                    <div className="max-h-60 overflow-auto">
                        <table className="w-full text-left text-xs">
                            <thead>
                                <tr>
                                    <th>UID</th>
                                    <th>{t('planning.exchange.task')}</th>
                                    <th>{t('planning.start')}</th>
                                    <th>{t('planning.end')}</th>
                                    <th>{t('planning.exchange.predecessors')}</th>
                                    <th>CPM</th>
                                </tr>
                            </thead>
                            <tbody>
                                {preview.rows.map((row) => (
                                    <tr key={row.uid}>
                                        <td>{row.uid}</td>
                                        <td>{row.name}</td>
                                        <td>{row.start ?? '—'}</td>
                                        <td>{row.finish ?? '—'}</td>
                                        <td>{row.links}</td>
                                        <td>{row.critical ? t('planning.exchange.critical') : '—'}</td>
                                    </tr>
                                ))}
                            </tbody>
                        </table>
                    </div>
                    <div className="flex flex-wrap items-center gap-2">
                        {uploadedPayload && canImport && (
                            <div className="flex flex-wrap items-center gap-3 rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] px-3 py-2 text-xs">
                                <strong className="text-[var(--text-primary)]">
                                    {t('planning.commitImportTitle')}
                                </strong>
                                <label className="flex items-center gap-1.5">
                                    <input
                                        type="checkbox"
                                        checked={importBaselines}
                                        onChange={(e) => setImportBaselines(e.target.checked)}
                                    />
                                    {t('planning.importBaselines')}
                                </label>
                                <label className="flex items-center gap-1.5">
                                    <input
                                        type="checkbox"
                                        checked={importCalendar}
                                        onChange={(e) => setImportCalendar(e.target.checked)}
                                    />
                                    {t('planning.importCalendar')}
                                </label>
                                <Button
                                    type="button"
                                    size="sm"
                                    className="h-7 text-xs"
                                    onClick={() => void run(commitImportToProject)}
                                >
                                    {t('planning.commitImportAction')}
                                </Button>
                            </div>
                        )}
                        <Button type="button" size="sm" variant="outline" onClick={() => setPreview(undefined)}>
                            {t('planning.exchange.returnToTimeline')}
                        </Button>
                        <Button
                            type="button"
                            size="sm"
                            variant="ghost"
                            onClick={() => save(new Blob([source], { type: 'application/json' }), 'json')}
                        >
                            PlannerCraft JSON ↓
                        </Button>
                    </div>
                    {importReport && (
                        <div className="space-y-1.5 rounded-md border border-emerald-500/40 bg-emerald-500/5 p-3 text-xs">
                            <p className="font-semibold text-emerald-700 dark:text-emerald-300">
                                {t('planning.reconciliationTitle')}
                            </p>
                            <p>
                                {t('planning.commitImportSuccess', {
                                    issues: importReport.issuesCreated,
                                    links: importReport.linksCreated,
                                })}
                                {importReport.baselinesCaptured > 0 &&
                                    ` · Baselines: ${importReport.baselinesCaptured}`}
                                {importReport.calendarHolidaysImported > 0 &&
                                    ` · Holidays: ${importReport.calendarHolidaysImported}`}
                            </p>
                            {importReport.unmappedResources.length > 0 && (
                                <p className="text-[var(--text-muted)]">
                                    {t('planning.unmappedResources')}: {importReport.unmappedResources.join(', ')}
                                </p>
                            )}
                        </div>
                    )}
                </>
            )}
            <div className="flex flex-wrap items-center gap-2">
                <strong>
                    {preview ? t('planning.exchange.exportPreview') : t('planning.exchange.exportTimeline')}
                </strong>
                {['pdf', 'svg', 'html', 'xml', 'xer'].map((format) => (
                    <Button
                        key={format}
                        type="button"
                        variant="outline"
                        size="sm"
                        onClick={() =>
                            void run(async () => {
                                const response = await request(projectId, {
                                    operation: 'export',
                                    format,
                                    strict: strict && format === 'xml',
                                    document: source,
                                });
                                save(await response.blob(), format);
                            })
                        }
                    >
                        {format === 'xml' ? 'MSPDI XML' : format.toUpperCase()} ↓
                    </Button>
                ))}
            </div>
            {canAnalyzeCosts && (
                <div className="space-y-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)]/40 p-3">
                    <div className="space-y-0.5">
                        <strong>{t('planning.exchange.projectEvmTitle')}</strong>
                        <p className="text-xs text-[var(--text-secondary)]">{t('planning.exchange.projectEvmHint')}</p>
                    </div>
                    <div className="flex flex-wrap items-end gap-2">
                        <label className="grid gap-1 text-xs">
                            <span>{t('planning.exchange.baselineSlot')}</span>
                            <Select value={baselineSlot} onValueChange={setBaselineSlot}>
                                <SelectTrigger
                                    aria-label={t('planning.exchange.baselineSlot')}
                                    className="h-8 w-40 text-xs"
                                >
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    {Array.from({ length: 11 }, (_, i) => (
                                        <SelectItem key={i} value={String(i)}>
                                            {t('planning.baseline')} {i} {baselineSlots.includes(i) ? '✓' : ''}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </label>
                        <label className="grid gap-1 text-xs">
                            <span>{t('planning.exchange.statusDate')}</span>
                            <input
                                className={field}
                                type="date"
                                value={evmStatusDate}
                                onChange={(e) => setEvmStatusDate(e.target.value)}
                                required
                            />
                        </label>
                        <Button size="sm" type="button" onClick={() => void run(calculateProjectEvm)}>
                            {t('planning.exchange.calculateProjectEvm')}
                        </Button>
                    </div>
                    {projectEvm && (
                        <div className="space-y-2 pt-1">
                            <p className="text-xs text-[var(--text-secondary)]" role="status">
                                {t('planning.exchange.diagnosticsSummary', {
                                    leaves: projectEvm.diagnostics.leaf_count,
                                    baselined: projectEvm.diagnostics.baselined_count,
                                    unbaselined: projectEvm.diagnostics.unbaselined_count,
                                    priced: projectEvm.diagnostics.priced_count,
                                    unpriced: projectEvm.diagnostics.unpriced_count,
                                    summaries: projectEvm.diagnostics.excluded_summary_count,
                                })}
                            </p>
                            {projectEvm.evm ? (
                                <EvmReportView evm={projectEvm.evm} />
                            ) : (
                                <p className="text-xs text-[var(--text-muted)]">
                                    {t('planning.exchange.noPricedBudget', {
                                        unpriced: projectEvm.diagnostics.unpriced_count,
                                        leaves: projectEvm.diagnostics.leaf_count,
                                    })}
                                </p>
                            )}
                        </div>
                    )}
                </div>
            )}
            <AnalysisForm
                key={preview ? `preview:${source}` : 'timeline'}
                source={source}
                tasks={tasks}
                today={today}
                submit={(data, show) =>
                    void run(async () => {
                        const report = data.get('action') === 'html';
                        const postings = data.getAll('date').map((date, i) => ({
                            date,
                            planned: Number(data.getAll('planned')[i]),
                            earned: Number(data.getAll('earned')[i]),
                            actual: Number(data.getAll('actual')[i]),
                        }));
                        const estimates = data.getAll('uid').map((uid, i) => ({
                            uid: Number(uid),
                            optimistic: Math.round(Number(data.getAll('optimistic')[i]) * 600),
                            likely: Math.round(Number(data.getAll('likely')[i]) * 600),
                            pessimistic: Math.round(Number(data.getAll('pessimistic')[i]) * 600),
                        }));
                        const response = await request(projectId, {
                            operation: report ? 'export' : 'analyze',
                            format: report ? 'html' : undefined,
                            document: source,
                            status: data.get('status'),
                            postings: postings.length ? JSON.stringify(postings) : undefined,
                            estimates: estimates.length ? JSON.stringify(estimates) : undefined,
                            trials: estimates.length ? Number(data.get('trials')) : undefined,
                        });
                        if (report) save(await response.blob(), 'html');
                        else show(await response.json());
                    })
                }
            />
            {busy && <p role="status">{t('planning.exchange.processing')}</p>}
            {error && (
                <p role="alert" className="text-red-600 dark:text-red-400">
                    {error}
                </p>
            )}
        </fieldset>
    );
}

function EvmReportView({ evm }: { evm: EvmReport }) {
    const peak = Math.max(1, ...evm.curve.flatMap((p) => [p.pv, p.ev ?? 0, p.ac ?? 0]));
    const metricKeys = ['bac', 'pv', 'ev', 'ac', 'sv', 'cv', 'spi', 'cpi', 'eac', 'etc', 'vac', 'tcpi_bac'] as const;
    return (
        <>
            <p className="text-xs tabular-nums">
                {metricKeys
                    .map((k) => {
                        const val = evm[k];
                        const label = k === 'tcpi_bac' ? 'TCPI' : k.toUpperCase();
                        const formatted =
                            val === null
                                ? '—'
                                : k === 'spi' || k === 'cpi' || k === 'tcpi_bac'
                                  ? val.toFixed(3)
                                  : val.toLocaleString();
                        return `${label} ${formatted}`;
                    })
                    .join(' · ')}
            </p>
            <div className="max-h-60 overflow-auto">
                <table className="w-full text-left text-xs tabular-nums">
                    <thead>
                        <tr>
                            <th>S-curve</th>
                            <th>PV</th>
                            <th>EV</th>
                            <th>AC</th>
                        </tr>
                    </thead>
                    <tbody>
                        {evm.curve.map((p) => (
                            <tr key={p.date}>
                                <td>{p.date}</td>
                                {[p.pv, p.ev, p.ac].map((n, i) => (
                                    <td key={i}>
                                        {n === null ? (
                                            '—'
                                        ) : (
                                            <>
                                                <meter max={peak} value={n} /> {n}
                                            </>
                                        )}
                                    </td>
                                ))}
                            </tr>
                        ))}
                    </tbody>
                </table>
            </div>
        </>
    );
}

interface FormProps {
    source: string;
    today: string;
    tasks: Task[];
    submit: (data: FormData, show: (result: Analysis) => void) => void;
}

function AnalysisForm({ today, tasks, source, submit }: FormProps) {
    const { t } = useTranslation();
    const [costs, setCosts] = useState(0);
    const [riskUids, setRiskUids] = useState<string[]>([]);
    const [selectionError, setSelectionError] = useState('');
    const [snapshot, setResult] = useState<{ source: string; analysis: Analysis }>();
    const result = snapshot?.source === source ? snapshot.analysis : undefined;
    const taskIdentity = useMemo(() => JSON.stringify(tasks.map(({ uid, name }) => [uid, name])), [tasks]);
    const evm = result?.evm;
    const risk = result?.risk;
    const risks = riskUids.length;
    return (
        <form
            className="space-y-2"
            onChange={() => setResult(undefined)}
            onSubmit={(e) => {
                e.preventDefault();
                if (risks > 0 && riskUids.some((uid) => !uid)) {
                    setSelectionError(t('planning.exchange.selectTask'));
                    return;
                }
                setSelectionError('');
                submit(new FormData(e.currentTarget, (e.nativeEvent as SubmitEvent).submitter), (analysis) =>
                    setResult({ source, analysis }),
                );
            }}
        >
            <div className="flex flex-wrap gap-2">
                <Button
                    size="sm"
                    variant="secondary"
                    type="button"
                    disabled={costs >= 1000}
                    onClick={() => {
                        setResult(undefined);
                        setCosts(costs + 1);
                    }}
                >
                    + EVM · {t('planning.exchange.periodCosts')}
                </Button>
                <Button
                    size="sm"
                    variant="secondary"
                    type="button"
                    disabled={!tasks.length || risks >= 100}
                    onClick={() => {
                        setResult(undefined);
                        setSelectionError('');
                        setRiskUids([...riskUids, '']);
                    }}
                >
                    + PERT · {t('planning.exchange.estimate')}
                </Button>
            </div>
            {costs > 0 && (
                <>
                    <label>
                        {t('planning.exchange.statusDate')}{' '}
                        <input className={field} name="status" type="date" defaultValue={today} required />
                    </label>
                    <p>{t('planning.exchange.minorCurrencyHint')}</p>
                    {Array.from({ length: costs }, (_, i) => (
                        <div className="flex flex-wrap gap-2" key={i}>
                            <label>
                                {t('planning.exchange.date')}{' '}
                                <input className={field} type="date" name="date" defaultValue={today} required />
                            </label>
                            {(['planned', 'earned', 'actual'] as const).map((name) => (
                                <label key={name}>
                                    {t(`planning.exchange.${name}`)}{' '}
                                    <input
                                        className={`${field} w-28`}
                                        type="number"
                                        name={name}
                                        required
                                        step="1"
                                        max={1e12}
                                        min={-1e12}
                                        defaultValue={0}
                                    />
                                </label>
                            ))}
                        </div>
                    ))}
                    <Button
                        variant="ghost"
                        size="sm"
                        type="button"
                        onClick={() => {
                            setResult(undefined);
                            setCosts(costs - 1);
                        }}
                    >
                        − EVM
                    </Button>
                </>
            )}
            {risks > 0 && (
                <>
                    <label>
                        Monte Carlo · {t('planning.exchange.trials')}{' '}
                        <input
                            className={field}
                            type="number"
                            name="trials"
                            min={10}
                            max={1000}
                            required
                            defaultValue={100}
                        />
                    </label>
                    <p>{t('planning.exchange.pertHint')}</p>
                    {riskUids.map((uid, i) => (
                        <div className="flex flex-wrap items-center gap-2" key={`${taskIdentity}-${i}`}>
                            <input type="hidden" name="uid" value={uid} />
                            <Select
                                value={uid}
                                onValueChange={(value) => {
                                    setResult(undefined);
                                    setSelectionError('');
                                    setRiskUids((current) => current.map((item, idx) => (idx === i ? value : item)));
                                }}
                            >
                                <SelectTrigger
                                    aria-label={t('planning.exchange.task')}
                                    className="h-8 w-64 max-w-64 text-xs"
                                >
                                    <SelectValue placeholder={t('planning.exchange.selectTask')} />
                                </SelectTrigger>
                                <SelectContent>
                                    {tasks.map((task) => (
                                        <SelectItem key={task.uid} value={String(task.uid)}>
                                            {task.uid} · {task.name}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                            {(['optimistic', 'likely', 'pessimistic'] as const).map((name) => (
                                <label key={name}>
                                    {t(`planning.exchange.${name}`)}{' '}
                                    <input
                                        className={`${field} w-24`}
                                        type="number"
                                        name={name}
                                        min={0}
                                        step="0.01"
                                        required
                                    />
                                </label>
                            ))}
                        </div>
                    ))}
                    {selectionError && (
                        <p role="alert" className="text-xs text-red-600 dark:text-red-400">
                            {selectionError}
                        </p>
                    )}
                    <Button
                        variant="ghost"
                        size="sm"
                        type="button"
                        onClick={() => {
                            setResult(undefined);
                            setSelectionError('');
                            setRiskUids((current) => current.slice(0, -1));
                        }}
                    >
                        − PERT
                    </Button>
                </>
            )}
            {costs + risks > 0 && (
                <div className="flex gap-2">
                    <Button size="sm" type="submit">
                        {t('planning.exchange.analyze')}
                    </Button>
                    <Button size="sm" type="submit" name="action" value="html" variant="outline">
                        {t('planning.exchange.htmlReport')} ↓
                    </Button>
                </div>
            )}
            {evm && <EvmReportView evm={evm} />}
            {risk && (
                <>
                    <p>
                        {t('planning.exchange.elapsedHours')} ·{' '}
                        {(['p10', 'p50', 'p80', 'p90'] as const)
                            .map((k) => `${k.toUpperCase()} ${hours(risk[k])} h`)
                            .join(' · ')}
                    </p>
                    <div className="grid gap-3 text-xs sm:grid-cols-2">
                        <div>
                            <strong>Histogram</strong>
                            {risk.histogram.map((b) => (
                                <p key={b.from}>
                                    <meter max={Math.max(...risk.histogram.map((bin) => bin.count))} value={b.count} />{' '}
                                    {hours(b.from)}–{hours(b.through)} h · {b.count}
                                </p>
                            ))}
                        </div>
                        <div>
                            <strong>Tornado</strong>
                            {risk.tornado.map((t) => (
                                <p key={t.uid}>
                                    <meter max={1} value={Math.abs(t.correlation)} />{' '}
                                    {tasks.find((task) => task.uid === t.uid)?.name} · r={t.correlation.toFixed(3)} ·
                                    CPM {(t.criticality * 100).toFixed(1)}%
                                </p>
                            ))}
                        </div>
                    </div>
                </>
            )}
        </form>
    );
}
