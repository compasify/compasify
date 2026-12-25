import {
    Activity,
    ChartColumn,
    ChartLine,
    ChartSpline,
    Compass,
    Flame,
    Hourglass,
    Layers,
    Milestone,
    Rocket,
    Target,
    TrendingUp,
    Users,
    Zap,
} from 'lucide-react';
import type { ComponentType } from 'react';
import type { TranslationKey } from '@/i18n';

export type ReportNeeds = 'sprints' | 'releases' | 'epics';

export const REPORTS = {
    explore: {
        group: 'work',
        icon: Compass,
        title: 'agile.reports.exploreTitle',
        desc: 'agile.reports.exploreDesc',
        guide: 'agile.reports.exploreGuide',
    },
    workload: {
        group: 'work',
        icon: Users,
        title: 'agile.reports.workloadTitle',
        desc: 'agile.reports.workloadDesc',
        guide: 'agile.reports.workloadGuide',
    },
    stages: {
        group: 'flow',
        icon: Milestone,
        title: 'agile.reports.stagesTitle',
        desc: 'agile.reports.stagesDesc',
        guide: 'agile.reports.stagesGuide',
    },
    'time-trends': {
        group: 'flow',
        icon: ChartLine,
        title: 'agile.reports.timeTrendsTitle',
        desc: 'agile.reports.timeTrendsDesc',
        guide: 'agile.reports.timeTrendsGuide',
    },
    'created-vs-resolved': {
        group: 'work',
        icon: TrendingUp,
        title: 'agile.reports.createdResolvedTitle',
        desc: 'agile.reports.createdResolvedDesc',
        guide: 'agile.reports.createdResolvedGuide',
    },
    breakdown: {
        group: 'work',
        icon: ChartColumn,
        title: 'agile.reports.breakdownTitle',
        desc: 'agile.reports.breakdownDesc',
        guide: 'agile.reports.breakdownGuide',
    },
    aging: {
        group: 'flow',
        icon: Hourglass,
        title: 'agile.reports.agingTitle',
        desc: 'agile.reports.agingDesc',
        guide: 'agile.reports.agingGuide',
    },
    control: {
        group: 'flow',
        icon: Target,
        title: 'agile.reports.controlTitle',
        desc: 'agile.reports.controlDesc',
        guide: 'agile.reports.controlGuide',
    },
    cfd: {
        group: 'flow',
        icon: Activity,
        title: 'agile.reports.cfdTitle',
        desc: 'agile.reports.cfdDesc',
        guide: 'agile.reports.cfdGuide',
    },
    burndown: {
        group: 'sprint',
        needs: 'sprints',
        icon: Flame,
        title: 'agile.reports.burndownTitle',
        desc: 'agile.reports.burndownDesc',
        guide: 'agile.reports.burndownGuide',
    },
    burnup: {
        group: 'sprint',
        needs: 'sprints',
        icon: ChartSpline,
        title: 'agile.reports.burnupTitle',
        desc: 'agile.reports.burnupDesc',
        guide: 'agile.reports.burnupGuide',
    },
    velocity: {
        group: 'sprint',
        needs: 'sprints',
        icon: Zap,
        title: 'agile.reports.velocityTitle',
        desc: 'agile.reports.velocityDesc',
        guide: 'agile.reports.velocityGuide',
    },
    'release-burndown': {
        group: 'planning',
        needs: 'releases',
        icon: Rocket,
        title: 'agile.reports.releaseBurndownTitle',
        desc: 'agile.reports.releaseBurndownDesc',
        guide: 'agile.reports.releaseBurndownGuide',
    },
    'epic-burndown': {
        group: 'planning',
        needs: 'epics',
        icon: Layers,
        title: 'agile.reports.epicBurndownTitle',
        desc: 'agile.reports.epicBurndownDesc',
        guide: 'agile.reports.epicBurndownGuide',
    },
} as const satisfies Record<
    string,
    {
        group: 'work' | 'flow' | 'sprint' | 'planning';
        needs?: ReportNeeds;
        icon: ComponentType<{ className?: string }>;
        title: TranslationKey;
        desc: TranslationKey;
        guide: TranslationKey;
    }
>;

export type ReportSlug = keyof typeof REPORTS;

export const REPORT_GROUPS = [
    { id: 'work', title: 'agile.reports.groupWork' },
    { id: 'flow', title: 'agile.reports.groupFlow' },
    { id: 'sprint', title: 'agile.reports.groupSprint' },
    { id: 'planning', title: 'agile.reports.groupPlanning' },
] as const satisfies { id: string; title: TranslationKey }[];

export const NEEDS_LABEL = {
    sprints: 'agile.reports.needsSprint',
    releases: 'agile.reports.needsRelease',
    epics: 'agile.reports.needsEpic',
} as const satisfies Record<ReportNeeds, TranslationKey>;

export function reportSlugs(): ReportSlug[] {
    return Object.keys(REPORTS) as ReportSlug[];
}
