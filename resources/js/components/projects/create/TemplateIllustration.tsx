import { cn } from '@/lib/utils';
import type { ProjectTemplateBlueprintDto } from '@/types/org';

type Variant =
    | 'board'
    | 'sprint'
    | 'queue'
    | 'pipeline'
    | 'timeline'
    | 'matrix'
    | 'canvas'
    | 'funnel'
    | 'document'
    | 'blank';

const VARIANT_BY_KEY: Record<string, Variant> = {
    software_scrum: 'sprint',
    bug_tracking: 'queue',
    it_service_desk: 'queue',
    dev_requests: 'queue',
    general_service: 'queue',
    it_asset_management: 'queue',
    hr_service: 'queue',
    finance_service: 'queue',
    facilities_service: 'queue',
    legal_service: 'queue',
    devops_release: 'pipeline',
    work_process_control: 'pipeline',
    recruitment_onboarding: 'pipeline',
    recruitment_tracking: 'pipeline',
    employee_review: 'pipeline',
    project_approvals: 'pipeline',
    budget_approvals: 'pipeline',
    rfp_process: 'pipeline',
    grant_tracking: 'pipeline',
    work_project_management: 'timeline',
    marketing_campaign: 'timeline',
    product_roadmap: 'timeline',
    go_to_market: 'timeline',
    event_planning: 'timeline',
    email_campaign: 'timeline',
    nonprofit_programs: 'timeline',
    community_management: 'timeline',
    financial_close: 'timeline',
    product_discovery: 'matrix',
    prioritization: 'matrix',
    budget_planning: 'matrix',
    design_ux: 'canvas',
    designs: 'canvas',
    documents: 'document',
    marketing_asset_creation: 'canvas',
    content_management: 'canvas',
    sales_pipeline: 'funnel',
    sales_lead_tracking: 'funnel',
    procurement: 'funnel',
    document_management: 'document',
    policy_management: 'document',
    ip_infringement: 'document',
    blank: 'blank',
};

function variantFor(bp: ProjectTemplateBlueprintDto): Variant {
    return VARIANT_BY_KEY[bp.key] ?? (bp.base_template === 'scrum' ? 'sprint' : 'board');
}

const PANEL = 'fill-[var(--bg-elevated)] stroke-[var(--border-default)]';
const LINE = 'fill-[var(--border-default)]';
const MUTED = 'fill-[var(--bg-subtle)]';

function Board({ accent, columns }: { accent: string; columns: number }) {
    const count = Math.min(Math.max(columns, 3), 4);
    const width = (208 - (count - 1) * 8) / count;
    const cardsPerColumn = [3, 2, 2, 1];
    return (
        <>
            {Array.from({ length: count }, (_, col) => {
                const x = 16 + col * (width + 8);
                return (
                    <g key={col}>
                        <rect x={x} y={18} width={width} height={104} rx={6} className={MUTED} />
                        <rect x={x + 6} y={25} width={width * 0.45} height={4} rx={2} className={LINE} />
                        {Array.from({ length: cardsPerColumn[col] }, (_, row) => {
                            const highlighted = col === 1 && row === 0;
                            return (
                                <g key={row}>
                                    <rect
                                        x={x + 5}
                                        y={36 + row * 27}
                                        width={width - 10}
                                        height={22}
                                        rx={4}
                                        className={PANEL}
                                        style={highlighted ? { stroke: accent, strokeWidth: 1.5 } : undefined}
                                    />
                                    <rect
                                        x={x + 10}
                                        y={42 + row * 27}
                                        width={(width - 20) * 0.8}
                                        height={3}
                                        rx={1.5}
                                        className={LINE}
                                    />
                                    <rect
                                        x={x + 10}
                                        y={49 + row * 27}
                                        width={10}
                                        height={4}
                                        rx={2}
                                        fill={accent}
                                        opacity={highlighted ? 1 : 0.45}
                                    />
                                </g>
                            );
                        })}
                    </g>
                );
            })}
        </>
    );
}

function Sprint({ accent }: { accent: string }) {
    return (
        <>
            <rect x={16} y={16} width={208} height={50} rx={6} className={PANEL} />
            <rect x={24} y={24} width={56} height={5} rx={2.5} fill={accent} />
            <rect x={176} y={23} width={40} height={8} rx={4} fill={accent} opacity={0.18} />
            {[0, 1].map((row) => (
                <g key={row}>
                    <rect x={24} y={37 + row * 13} width={6} height={6} rx={1.5} fill={accent} opacity={0.7} />
                    <rect x={36} y={38.5 + row * 13} width={row ? 90 : 120} height={3} rx={1.5} className={LINE} />
                    <rect x={196} y={37 + row * 13} width={20} height={6} rx={3} className={MUTED} />
                </g>
            ))}
            <rect x={16} y={74} width={208} height={50} rx={6} className={MUTED} />
            <rect x={24} y={82} width={40} height={5} rx={2.5} className={LINE} />
            {[0, 1].map((row) => (
                <g key={row}>
                    <rect x={24} y={95 + row * 13} width={6} height={6} rx={1.5} className={LINE} />
                    <rect x={36} y={96.5 + row * 13} width={row ? 70 : 104} height={3} rx={1.5} className={LINE} />
                </g>
            ))}
        </>
    );
}

function Queue({ accent }: { accent: string }) {
    const priorities = [1, 0.7, 0.45, 0.25];
    return (
        <>
            <rect x={16} y={16} width={208} height={108} rx={6} className={PANEL} />
            <rect x={16} y={16} width={208} height={18} rx={6} className={MUTED} />
            <rect x={26} y={23} width={36} height={4} rx={2} className={LINE} />
            <rect x={150} y={23} width={24} height={4} rx={2} className={LINE} />
            {priorities.map((opacity, row) => {
                const y = 42 + row * 20;
                return (
                    <g key={row}>
                        {row === 0 && (
                            <rect x={20} y={y - 4} width={200} height={18} rx={4} fill={accent} opacity={0.1} />
                        )}
                        <circle cx={30} cy={y + 5} r={4} fill={accent} opacity={opacity} />
                        <rect x={42} y={y + 3} width={row % 2 ? 70 : 92} height={4} rx={2} className={LINE} />
                        <rect x={150} y={y + 1} width={30} height={8} rx={4} className={MUTED} />
                        <circle cx={204} cy={y + 5} r={5} className={MUTED} />
                    </g>
                );
            })}
        </>
    );
}

function Pipeline({ accent }: { accent: string }) {
    const stages = [34, 86, 138, 190];
    return (
        <>
            <rect x={28} y={68} width={168} height={3} rx={1.5} className={LINE} />
            <rect x={28} y={68} width={110} height={3} rx={1.5} fill={accent} />
            {stages.map((cx, i) => {
                const done = i < 2;
                const current = i === 2;
                return (
                    <g key={cx}>
                        <circle
                            cx={cx}
                            cy={69.5}
                            r={current ? 11 : 9}
                            className={done || current ? undefined : PANEL}
                            fill={done ? accent : undefined}
                            style={
                                current ? { fill: 'var(--bg-elevated)', stroke: accent, strokeWidth: 2.5 } : undefined
                            }
                        />
                        {done && (
                            <path
                                d={`M${cx - 4} ${69.5} l3 3 l5 -6`}
                                fill="none"
                                stroke="white"
                                strokeWidth={2}
                                strokeLinecap="round"
                                strokeLinejoin="round"
                            />
                        )}
                        <rect x={cx - 16} y={88} width={32} height={4} rx={2} className={LINE} />
                        <rect x={cx - 10} y={96} width={20} height={3} rx={1.5} className={MUTED} />
                    </g>
                );
            })}
            <rect x={112} y={24} width={52} height={26} rx={5} className={PANEL} style={{ stroke: accent }} />
            <rect x={119} y={31} width={30} height={3} rx={1.5} className={LINE} />
            <rect x={119} y={39} width={18} height={4} rx={2} fill={accent} opacity={0.6} />
        </>
    );
}

function Timeline({ accent }: { accent: string }) {
    const bars = [
        { x: 28, w: 70, o: 1 },
        { x: 64, w: 88, o: 0.65 },
        { x: 110, w: 64, o: 0.4 },
        { x: 150, w: 58, o: 0.25 },
    ];
    return (
        <>
            <rect x={16} y={16} width={208} height={108} rx={6} className={PANEL} />
            {[60, 104, 148, 192].map((x) => (
                <rect key={x} x={x} y={24} width={1} height={92} className={LINE} />
            ))}
            {bars.map((bar, row) => (
                <rect
                    key={row}
                    x={bar.x}
                    y={34 + row * 20}
                    width={bar.w}
                    height={11}
                    rx={5.5}
                    fill={accent}
                    opacity={bar.o}
                />
            ))}
            <rect x={130} y={20} width={2} height={100} rx={1} fill={accent} />
            <circle cx={131} cy={20} r={3.5} fill={accent} />
        </>
    );
}

function Matrix({ accent }: { accent: string }) {
    const ideas = [
        { cx: 168, cy: 40, r: 9, o: 1 },
        { cx: 150, cy: 58, r: 6, o: 0.7 },
        { cx: 92, cy: 48, r: 7, o: 0.45 },
        { cx: 186, cy: 92, r: 5, o: 0.45 },
        { cx: 76, cy: 98, r: 6, o: 0.25 },
        { cx: 112, cy: 86, r: 4, o: 0.35 },
    ];
    return (
        <>
            <rect x={16} y={16} width={208} height={108} rx={6} className={PANEL} />
            <rect x={120} y={22} width={98} height={47} rx={4} fill={accent} opacity={0.08} />
            <rect x={120} y={22} width={1} height={96} className={LINE} />
            <rect x={22} y={69} width={196} height={1} className={LINE} />
            {ideas.map((idea, i) => (
                <circle key={i} cx={idea.cx} cy={idea.cy} r={idea.r} fill={accent} opacity={idea.o} />
            ))}
        </>
    );
}

function Canvas({ accent }: { accent: string }) {
    return (
        <>
            <rect x={16} y={20} width={92} height={64} rx={6} className={PANEL} />
            <rect x={24} y={28} width={76} height={30} rx={3} fill={accent} opacity={0.15} />
            <circle cx={40} cy={43} r={7} fill={accent} opacity={0.55} />
            <rect x={24} y={66} width={48} height={4} rx={2} className={LINE} />
            <rect x={120} y={20} width={104} height={30} rx={6} className={PANEL} />
            <rect x={128} y={29} width={56} height={4} rx={2} className={LINE} />
            <rect x={128} y={37} width={36} height={4} rx={2} className={MUTED} />
            <rect
                x={120}
                y={58}
                width={104}
                height={66}
                rx={6}
                className={PANEL}
                style={{ stroke: accent, strokeDasharray: '4 3' }}
            />
            <rect x={130} y={68} width={38} height={46} rx={3} className={MUTED} />
            <rect x={174} y={68} width={40} height={20} rx={3} className={MUTED} />
            <rect x={174} y={94} width={40} height={20} rx={3} fill={accent} opacity={0.35} />
            <rect x={16} y={92} width={92} height={32} rx={6} className={MUTED} />
            {[0, 1, 2, 3].map((i) => (
                <circle key={i} cx={30 + i * 18} cy={108} r={5} fill={accent} opacity={1 - i * 0.22} />
            ))}
        </>
    );
}

function Funnel({ accent }: { accent: string }) {
    const stages = [
        { w: 168, o: 0.25 },
        { w: 136, o: 0.4 },
        { w: 104, o: 0.6 },
        { w: 72, o: 1 },
    ];
    return (
        <>
            {stages.map((stage, i) => {
                const y = 20 + i * 26;
                const x = 120 - stage.w / 2;
                return (
                    <g key={i}>
                        <rect x={x} y={y} width={stage.w} height={20} rx={5} fill={accent} opacity={stage.o} />
                        <rect x={x + 8} y={y + 8} width={stage.w * 0.3} height={4} rx={2} className={PANEL} />
                    </g>
                );
            })}
            <rect x={186} y={98} width={38} height={22} rx={5} className={PANEL} style={{ stroke: accent }} />
            <path
                d="M197 109l4 4l8 -8"
                fill="none"
                stroke={accent}
                strokeWidth={2}
                strokeLinecap="round"
                strokeLinejoin="round"
            />
        </>
    );
}

function DocumentStack({ accent }: { accent: string }) {
    return (
        <>
            <rect x={60} y={26} width={96} height={104} rx={6} className={MUTED} />
            <rect x={72} y={16} width={96} height={108} rx={6} className={PANEL} />
            <rect x={84} y={30} width={48} height={6} rx={3} fill={accent} />
            {[0, 1, 2, 3, 4].map((row) => (
                <rect
                    key={row}
                    x={84}
                    y={46 + row * 12}
                    width={row === 4 ? 40 : 72}
                    height={4}
                    rx={2}
                    className={LINE}
                />
            ))}
            <circle cx={180} cy={102} r={16} className={PANEL} style={{ stroke: accent, strokeWidth: 2 }} />
            <path
                d="M172 102l5 5l10 -10"
                fill="none"
                stroke={accent}
                strokeWidth={2.5}
                strokeLinecap="round"
                strokeLinejoin="round"
            />
        </>
    );
}

function Blank() {
    return (
        <>
            {[0, 1, 2].map((col) => (
                <rect
                    key={col}
                    x={16 + col * 72}
                    y={18}
                    width={64}
                    height={104}
                    rx={6}
                    fill="none"
                    className="stroke-[var(--border-strong)]"
                    strokeDasharray="4 4"
                />
            ))}
            <circle cx={120} cy={70} r={14} className="fill-[var(--bg-elevated)] stroke-[var(--border-strong)]" />
            <path
                d="M120 63v14M113 70h14"
                className="stroke-[var(--text-muted)]"
                strokeWidth={2}
                strokeLinecap="round"
            />
        </>
    );
}

export function TemplateIllustration({
    blueprint,
    color,
    className,
}: {
    blueprint: ProjectTemplateBlueprintDto;
    color?: string;
    className?: string;
}) {
    const accent = color || blueprint.color || '#0C66E4';
    const variant = variantFor(blueprint);

    return (
        <svg viewBox="0 0 240 140" role="presentation" aria-hidden="true" className={cn('h-full w-full', className)}>
            {variant === 'board' && <Board accent={accent} columns={blueprint.board.columns.length} />}
            {variant === 'sprint' && <Sprint accent={accent} />}
            {variant === 'queue' && <Queue accent={accent} />}
            {variant === 'pipeline' && <Pipeline accent={accent} />}
            {variant === 'timeline' && <Timeline accent={accent} />}
            {variant === 'matrix' && <Matrix accent={accent} />}
            {variant === 'canvas' && <Canvas accent={accent} />}
            {variant === 'funnel' && <Funnel accent={accent} />}
            {variant === 'document' && <DocumentStack accent={accent} />}
            {variant === 'blank' && <Blank />}
        </svg>
    );
}
