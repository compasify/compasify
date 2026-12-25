import { Head, Link } from '@inertiajs/react';
import { ArrowLeft, Download, FileSpreadsheet, ImageDown, Lightbulb } from 'lucide-react';
import { type ReactNode, useRef } from 'react';
import { downloadChartImages } from '@/components/charts/EChart';
import { EmptyState } from '@/components/empty/EmptyState';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { type TranslationKey, useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import { type CsvCell, downloadCsv } from '@/lib/csv';
import type { SprintDto, SprintState } from '@/types/board';
import type { Project } from '@/types/org';
import { PERIODS } from './reportData';
import { REPORTS, type ReportSlug } from './reportCatalog';

const SPRINT_STATES = {
    future: 'agile.reports.stateFuture',
    active: 'agile.reports.stateActive',
    closed: 'agile.reports.stateClosed',
} as const satisfies Record<SprintState, TranslationKey>;

export function useSprintState() {
    const { t } = useTranslation();
    return (state: SprintState) => t(SPRINT_STATES[state]);
}

/** Frame shared by every report: title, filters, export, headline numbers and how to read it. */
export function ReportPage({
    project,
    slug,
    titleTestId,
    controls,
    toolbar,
    stats,
    csv,
    image = true,
    empty,
    children,
}: {
    project: Project;
    slug: ReportSlug;
    titleTestId: string;
    controls?: ReactNode;
    /** Choices that need a row of their own above the numbers. */
    toolbar?: ReactNode;
    stats?: ReactNode;
    csv?: () => CsvCell[][];
    /** False when the bars are plain HTML, which cannot be saved as a picture. */
    image?: boolean;
    /** Why there is nothing to draw. Replaces the numbers and the chart. */
    empty?: { title: string; action?: { label: string; href: string } };
    children: ReactNode;
}) {
    const { t } = useTranslation();
    const contentRef = useRef<HTMLDivElement>(null);
    const report = REPORTS[slug];
    const Icon = report.icon;
    const filename = `${project.key}-${slug}`;

    return (
        <ProjectLayout project={project} activeTab="reports" tabs>
            <Head title={`${project.key} · ${t(report.title)}`} />
            <div className="mx-auto max-w-6xl space-y-4">
                <div className="flex flex-wrap items-start justify-between gap-3 lg:flex-nowrap">
                    <div className="min-w-0 max-w-2xl">
                        <Link
                            href={`/projects/${project.id}/reports`}
                            className="inline-flex items-center gap-1 text-xs text-[var(--text-muted)] hover:underline"
                        >
                            <ArrowLeft className="size-3.5" />
                            {t('agile.reports.allReports')}
                        </Link>
                        <h2
                            className="mt-1 flex items-center gap-2 text-xl font-semibold tracking-tight"
                            data-testid={titleTestId}
                        >
                            <Icon className="size-5 shrink-0 text-[var(--accent-fg)]" />
                            {t(report.title)}
                        </h2>
                        <p className="mt-1 text-sm text-[var(--text-muted)]">{t(report.desc)}</p>
                    </div>
                    <div className="flex flex-wrap items-center gap-2 lg:shrink-0">
                        {controls}
                        {!empty && (
                            <DropdownMenu>
                                <DropdownMenuTrigger asChild>
                                    <Button variant="outline" size="sm" data-testid="report-export">
                                        <Download className="size-3.5" />
                                        {t('agile.reports.export')}
                                    </Button>
                                </DropdownMenuTrigger>
                                <DropdownMenuContent align="end">
                                    {csv && (
                                        <DropdownMenuItem onSelect={() => downloadCsv(`${filename}.csv`, csv())}>
                                            <FileSpreadsheet className="size-4" />
                                            {t('agile.reports.exportCsv')}
                                        </DropdownMenuItem>
                                    )}
                                    {image && (
                                        <DropdownMenuItem
                                            onSelect={() =>
                                                contentRef.current && downloadChartImages(contentRef.current, filename)
                                            }
                                        >
                                            <ImageDown className="size-4" />
                                            {t('agile.reports.exportImage')}
                                        </DropdownMenuItem>
                                    )}
                                </DropdownMenuContent>
                            </DropdownMenu>
                        )}
                    </div>
                </div>

                {empty ? (
                    <EmptyState
                        variant="generic"
                        title={empty.title}
                        description={t(report.guide)}
                        actionLabel={empty.action?.label}
                        actionHref={empty.action?.href}
                    />
                ) : (
                    <>
                        {toolbar}
                        {stats && <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">{stats}</div>}
                        <div ref={contentRef} className="space-y-4">
                            {children}
                        </div>
                        <p className="flex items-start gap-2 text-sm text-[var(--text-secondary)]">
                            <Lightbulb className="mt-0.5 size-4 shrink-0 text-[var(--accent-fg)]" />
                            <span>
                                <span className="font-semibold">{t('agile.reports.howToRead')}</span> {t(report.guide)}
                            </span>
                        </p>
                    </>
                )}
            </div>
        </ProjectLayout>
    );
}

export function ReportCard({
    title,
    actions,
    flush = false,
    children,
}: {
    title: ReactNode;
    actions?: ReactNode;
    /** For tables, which run edge to edge. */
    flush?: boolean;
    children: ReactNode;
}) {
    return (
        <Card className="h-full overflow-hidden">
            <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-2 space-y-0 px-4 py-3">
                <CardTitle className="min-w-0 text-sm font-semibold">{title}</CardTitle>
                {actions}
            </CardHeader>
            <CardContent className={flush ? 'p-0' : 'px-4 pt-0 pb-4'}>{children}</CardContent>
        </Card>
    );
}

export interface ReportColumn<Row> {
    title: string;
    cell: (row: Row) => ReactNode;
    align?: 'right';
}

export function ReportTable<Row>({
    columns,
    rows,
    rowKey,
}: {
    columns: ReportColumn<Row>[];
    rows: Row[];
    rowKey: (row: Row, index: number) => string | number;
}) {
    return (
        <div className="overflow-x-auto">
            <table className="w-full text-left text-[13px]">
                <thead className="border-y border-[var(--border-subtle)] bg-[var(--bg-surface)] text-xs text-[var(--text-muted)]">
                    <tr>
                        {columns.map((column) => (
                            <th
                                key={column.title}
                                scope="col"
                                className={`px-4 py-2 font-medium whitespace-nowrap ${column.align === 'right' ? 'text-right' : ''}`}
                            >
                                {column.title}
                            </th>
                        ))}
                    </tr>
                </thead>
                <tbody className="divide-y divide-[var(--border-subtle)]">
                    {rows.map((row, index) => (
                        <tr key={rowKey(row, index)} className="hover:bg-[var(--bg-hover)]/40">
                            {columns.map((column) => (
                                <td
                                    key={column.title}
                                    className={`px-4 py-2 ${column.align === 'right' ? 'text-right whitespace-nowrap tabular-nums' : ''}`}
                                >
                                    {column.cell(row)}
                                </td>
                            ))}
                        </tr>
                    ))}
                </tbody>
            </table>
        </div>
    );
}

export function IssueLink({ issueKey }: { issueKey: string }) {
    return (
        <Link
            href={`/browse/${issueKey}`}
            className="font-mono font-medium whitespace-nowrap text-[var(--accent-fg)] hover:underline"
        >
            {issueKey}
        </Link>
    );
}

export function OptionSelect({
    label,
    value,
    options,
    onChange,
    className = 'w-40',
    testId,
}: {
    label: string;
    value: string;
    options: { value: string; label: string }[];
    onChange: (value: string) => void;
    className?: string;
    testId?: string;
}) {
    return (
        <Select value={value} onValueChange={onChange}>
            <SelectTrigger className={`h-8 text-xs ${className}`} aria-label={label} data-testid={testId}>
                <SelectValue placeholder={label} />
            </SelectTrigger>
            <SelectContent>
                {options.map((option) => (
                    <SelectItem key={option.value} value={option.value}>
                        {option.label}
                    </SelectItem>
                ))}
            </SelectContent>
        </Select>
    );
}

export function PeriodSelect({ days, onChange }: { days: number; onChange: (days: number) => void }) {
    const { t } = useTranslation();
    const periods = PERIODS.includes(days) ? PERIODS : [...PERIODS, days].sort((a, b) => a - b);
    return (
        <OptionSelect
            label={t('agile.reports.period')}
            value={String(days)}
            onChange={(value) => onChange(Number(value))}
            options={periods.map((count) => ({
                value: String(count),
                label: t('agile.reports.lastDays', { count }),
            }))}
            testId="report-period"
        />
    );
}

export function MeasureSelect({ value, onChange }: { value: string; onChange: (value: string) => void }) {
    const { t } = useTranslation();
    return (
        <OptionSelect
            label={t('agile.reports.measure')}
            value={value}
            onChange={onChange}
            options={[
                { value: 'points', label: t('agile.reports.metricPoints') },
                { value: 'count', label: t('agile.reports.metricCount') },
            ]}
        />
    );
}

export function SprintSelect({
    sprints,
    value,
    onChange,
}: {
    sprints: SprintDto[];
    value: SprintDto | null;
    onChange: (id: string) => void;
}) {
    const { t } = useTranslation();
    const stateLabel = useSprintState();
    return (
        <OptionSelect
            label={t('agile.reports.selectSprint')}
            value={value ? String(value.id) : ''}
            onChange={onChange}
            className="w-52"
            options={sprints.map((sprint) => ({
                value: String(sprint.id),
                label: `${sprint.name} · ${stateLabel(sprint.state)}`,
            }))}
        />
    );
}

/** Small on-page switch between two or more readings of the same data. */
export function SegmentedControl<Value extends string>({
    label,
    value,
    options,
    onChange,
}: {
    label: string;
    value: Value;
    options: { value: Value; label: string }[];
    onChange: (value: Value) => void;
}) {
    return (
        <div
            role="group"
            aria-label={label}
            className="flex max-w-full gap-0.5 overflow-x-auto rounded-md border border-[var(--border-default)] bg-[var(--bg-subtle)] p-0.5 [scrollbar-width:none]"
        >
            {options.map((option) => (
                <button
                    key={option.value}
                    type="button"
                    aria-pressed={option.value === value}
                    onClick={() => onChange(option.value)}
                    className={`cursor-pointer rounded px-2.5 py-1 text-xs font-medium whitespace-nowrap focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:outline-none ${
                        option.value === value
                            ? 'bg-[var(--bg-elevated)] text-[var(--text-primary)] shadow-2xs'
                            : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                    }`}
                >
                    {option.label}
                </button>
            ))}
        </div>
    );
}
