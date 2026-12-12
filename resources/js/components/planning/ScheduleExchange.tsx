import { useMemo, useState } from 'react';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';
import { buildJsonHeaders } from '@/lib/http';

interface Props {
    projectId: number;
    scheduleDocument: string;
    today: string;
    canImport: boolean;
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
interface Analysis {
    evm: null | {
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
    };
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
        throw new Error(body?.errors?.document?.[0] ?? body?.message ?? response.statusText);
    }
    return response;
}

export function ScheduleExchange(props: Props) {
    const { locale } = useTranslation();
    const [opened, setOpened] = useState(false);
    return (
        <details
            className="min-w-0 rounded-md border border-[var(--border-default)] p-3 text-sm"
            onToggle={(event) => {
                if (event.currentTarget.open) setOpened(true);
            }}
        >
            <summary className="cursor-pointer font-medium">
                {locale === 'vi' ? 'Trao đổi lịch trình' : 'Schedule exchange'} · EVM · PERT
            </summary>
            {opened && <Panel key={props.projectId} {...props} vi={locale === 'vi'} />}
        </details>
    );
}

function Panel({ projectId, scheduleDocument, today, canImport, vi }: Props & { vi: boolean }) {
    const [preview, setPreview] = useState<Preview>();
    const [strict, setStrict] = useState(false);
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
        if (!(file instanceof File) || !file.size || file.size > 3_000_000)
            throw new Error(vi ? 'Chọn tệp tối đa 3 MB.' : 'Choose a non-empty file up to 3 MB.');
        const bytes = new Uint8Array(await file.arrayBuffer());
        let data = '';
        for (let i = 0; i < bytes.length; i += 8192) data += String.fromCharCode(...bytes.subarray(i, i + 8192));
        const format = file.name.split('.').pop()?.toLowerCase();
        const response = await request(projectId, {
            operation: 'import',
            format,
            strict: strict && format === 'xml',
            document: btoa(data),
            day_first: form.get('order') === 'day',
        });
        setPreview(await response.json());
    }

    return (
        <fieldset disabled={busy} className="mt-3 min-w-0 space-y-3" aria-busy={busy}>
            <label className="flex items-center gap-2">
                <input type="checkbox" checked={strict} onChange={(e) => setStrict(e.target.checked)} />
                {vi
                    ? 'Kiểm tra XSD nghiêm ngặt khi nhập hoặc xuất MSPDI XML'
                    : 'Require strict XSD validation for MSPDI XML imports and exports'}
            </label>
            <p className="text-xs text-[var(--text-secondary)]">
                {vi
                    ? 'XML chỉ hỗ trợ một số phần mở rộng. Nếu phát hiện mất dữ liệu, hệ thống sẽ dừng xuất. Chế độ nghiêm ngặt cần lược đồ Project SDK trên máy chủ.'
                    : 'XML supports a subset of extensions. Export stops on detected data loss. Strict mode requires a server-side Project SDK schema.'}
            </p>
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
                        MPP / MPT / XML / XER / PDF ≤ 3 MB{' '}
                        <input required type="file" name="file" accept=".mpp,.mpt,.xml,.xer,.pdf" />
                    </label>
                    <label>
                        PDF{' '}
                        <select className={field} name="order" defaultValue={vi ? 'day' : 'month'}>
                            <option value="day">DD/MM</option>
                            <option value="month">MM/DD</option>
                        </select>
                    </label>
                    <Button size="sm" type="submit">
                        {vi ? 'Xem trước' : 'Preview file'}
                    </Button>
                </form>
            )}
            {preview && (
                <>
                    <p role="status">
                        {vi ? 'Bản xem trước riêng, không ghi issue.' : 'Isolated preview. No issues saved.'}{' '}
                        {preview.rows.length} {vi ? 'tác vụ' : 'tasks'} · {preview.diagnostics}{' '}
                        {vi ? 'chẩn đoán' : 'diagnostics'}
                        {preview.xsd_validated && (vi ? ' · Đã xác thực XSD' : ' · XSD validated')}
                    </p>
                    {preview.warning_count > 0 && (
                        <details className="max-h-40 overflow-auto text-xs">
                            <summary className="cursor-pointer font-medium">
                                {preview.format.toUpperCase()} · {preview.warning_count}{' '}
                                {vi ? 'chẩn đoán chuyển đổi' : 'conversion diagnostics'}
                                {preview.warning_count > preview.warnings.length &&
                                    (vi ? ' (50 cảnh báo đầu)' : ' (first 50)')}
                            </summary>
                            <ul className="list-inside list-disc">
                                {preview.warnings.map((warning, i) => (
                                    <li key={i}>
                                        {warning.code.replaceAll('_', ' ')}
                                        {warning.id != null && ` · ID ${warning.id}`}
                                        {warning.page != null && ` · ${vi ? 'trang' : 'page'} ${warning.page}`}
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
                                    <th>{vi ? 'Tác vụ' : 'Task'}</th>
                                    <th>{vi ? 'Bắt đầu' : 'Start'}</th>
                                    <th>{vi ? 'Kết thúc' : 'Finish'}</th>
                                    <th>{vi ? 'Tiền nhiệm' : 'Predecessors'}</th>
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
                                        <td>{row.critical ? (vi ? 'Găng' : 'Critical') : '—'}</td>
                                    </tr>
                                ))}
                            </tbody>
                        </table>
                    </div>
                    <Button type="button" size="sm" variant="outline" onClick={() => setPreview(undefined)}>
                        {vi ? 'Về Timeline' : 'Return to timeline'}
                    </Button>
                    <Button
                        type="button"
                        size="sm"
                        variant="ghost"
                        onClick={() => save(new Blob([source], { type: 'application/json' }), 'json')}
                    >
                        PlannerCraft JSON ↓
                    </Button>
                </>
            )}
            <div className="flex flex-wrap items-center gap-2">
                <strong>
                    {preview
                        ? vi
                            ? 'Xuất bản xem trước'
                            : 'Export preview'
                        : vi
                          ? 'Xuất toàn bộ lịch'
                          : 'Export full timeline'}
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
            <AnalysisForm
                key={preview ? `preview:${source}` : 'timeline'}
                source={source}
                tasks={tasks}
                today={today}
                vi={vi}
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
            {busy && <p role="status">{vi ? 'Đang xử lý…' : 'Processing…'}</p>}
            {error && (
                <p role="alert" className="text-red-600 dark:text-red-400">
                    {error}
                </p>
            )}
        </fieldset>
    );
}

interface FormProps {
    source: string;
    today: string;
    vi: boolean;
    tasks: Task[];
    submit: (data: FormData, show: (result: Analysis) => void) => void;
}

function AnalysisForm({ today, vi, tasks, source, submit }: FormProps) {
    const [costs, setCosts] = useState(0);
    const [risks, setRisks] = useState(0);
    const [snapshot, setResult] = useState<{ source: string; analysis: Analysis }>();
    const result = snapshot?.source === source ? snapshot.analysis : undefined;
    // Local UIDs can be reassigned when the outline changes. Keep estimates but require a fresh selection then.
    const taskIdentity = useMemo(() => JSON.stringify(tasks.map(({ uid, name }) => [uid, name])), [tasks]);
    const evm = result?.evm;
    const risk = result?.risk;
    const peak = Math.max(1, ...(evm?.curve.flatMap((p) => [p.pv, p.ev ?? 0, p.ac ?? 0]) ?? []));
    return (
        <form
            className="space-y-2"
            onChange={() => setResult(undefined)}
            onSubmit={(e) => {
                e.preventDefault();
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
                    + EVM · {vi ? 'Chi phí theo kỳ' : 'Period costs'}
                </Button>
                <Button
                    size="sm"
                    variant="secondary"
                    type="button"
                    disabled={!tasks.length || risks >= 100}
                    onClick={() => {
                        setResult(undefined);
                        setRisks(risks + 1);
                    }}
                >
                    + PERT · {vi ? 'Ước tính' : 'Estimate'}
                </Button>
            </div>
            {costs > 0 && (
                <>
                    <label>
                        {vi ? 'Ngày báo cáo' : 'Status date'}{' '}
                        <input className={field} name="status" type="date" defaultValue={today} required />
                    </label>
                    <p>
                        {vi
                            ? 'Đơn vị tiền nhỏ nhất, nhập cả kế hoạch tương lai.'
                            : 'Minor currency units. Include planned costs for future periods.'}
                    </p>
                    {Array.from({ length: costs }, (_, i) => (
                        <div className="flex flex-wrap gap-2" key={i}>
                            <label>
                                {vi ? 'Ngày' : 'Date'}{' '}
                                <input className={field} type="date" name="date" defaultValue={today} required />
                            </label>
                            {(['planned', 'earned', 'actual'] as const).map((name, j) => (
                                <label key={name}>
                                    {vi ? ['Kế hoạch', 'Đạt được', 'Thực tế'][j] : ['Planned', 'Earned', 'Actual'][j]}{' '}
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
                        Monte Carlo · {vi ? 'Số lần chạy' : 'Trials'}{' '}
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
                    <p>{vi ? 'Tác vụ lá tự động chưa bắt đầu · giờ' : 'Unstarted automatic leaf tasks · hours'}</p>
                    {Array.from({ length: risks }, (_, i) => (
                        <div className="flex flex-wrap gap-2" key={i}>
                            <select
                                key={taskIdentity}
                                className={`${field} max-w-64`}
                                name="uid"
                                required
                                aria-label={vi ? 'Tác vụ' : 'Task'}
                                defaultValue=""
                            >
                                <option value="">{vi ? 'Chọn tác vụ' : 'Select task'}</option>
                                {tasks.map((task) => (
                                    <option key={task.uid} value={task.uid}>
                                        {task.uid} · {task.name}
                                    </option>
                                ))}
                            </select>
                            {['optimistic', 'likely', 'pessimistic'].map((name, j) => (
                                <label key={name}>
                                    {vi
                                        ? ['Lạc quan', 'Khả dĩ', 'Bi quan'][j]
                                        : ['Optimistic', 'Likely', 'Pessimistic'][j]}{' '}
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
                    <Button
                        variant="ghost"
                        size="sm"
                        type="button"
                        onClick={() => {
                            setResult(undefined);
                            setRisks(risks - 1);
                        }}
                    >
                        − PERT
                    </Button>
                </>
            )}
            {costs + risks > 0 && (
                <div className="flex gap-2">
                    <Button size="sm" type="submit">
                        {vi ? 'Phân tích' : 'Analyze'}
                    </Button>
                    <Button size="sm" type="submit" name="action" value="html" variant="outline">
                        {vi ? 'Báo cáo HTML' : 'HTML with analysis'} ↓
                    </Button>
                </div>
            )}
            {evm && (
                <>
                    <p>
                        {(['bac', 'pv', 'ev', 'ac', 'sv', 'cv', 'spi', 'cpi', 'eac'] as const)
                            .map((k) => `${k.toUpperCase()} ${evm[k]?.toLocaleString() ?? '—'}`)
                            .join(' · ')}
                    </p>
                    <div className="max-h-60 overflow-auto">
                        <table className="w-full text-left text-xs">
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
            )}
            {risk && (
                <>
                    <p>
                        {vi ? 'Thời gian trôi qua' : 'Elapsed hours'} ·{' '}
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
