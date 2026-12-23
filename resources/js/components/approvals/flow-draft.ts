import { isGeneratedStepName } from '@/components/approvals/labels';
import type { ApprovalFlowSettings, ApprovalFlowSource, ApprovalFlowStep, ApprovalPreset } from '@/types/approvals';

export const MAX_STEPS = 5;

export interface StepDraft extends ApprovalFlowStep {
    /** Identifies the step on screen while steps move around. */
    key: number;
}

export interface FlowDraft {
    preset: ApprovalPreset;
    steps: StepDraft[];
}

let lastKey = 0;

export function newStep(step?: Partial<ApprovalFlowStep>): StepDraft {
    lastKey += 1;
    return { rule: { mode: 'all', count: 1 }, sources: [], ...step, key: lastKey };
}

/** What each ready-made choice stands for, so that Custom can start from the one in use. */
const READY_MADE: Partial<Record<ApprovalPreset, ApprovalFlowStep[]>> = {
    submitter_choice: [{ rule: { mode: 'all', count: 1 }, sources: [{ type: 'submitter_choice' }] }],
    team_lead: [{ rule: { mode: 'any', count: 1 }, sources: [{ type: 'submitter_team_lead' }] }],
    team_lead_then_admins: [
        { rule: { mode: 'any', count: 1 }, sources: [{ type: 'submitter_team_lead' }] },
        { rule: { mode: 'any', count: 1 }, sources: [{ type: 'subject_admins' }] },
    ],
};

const isNamed = (source: ApprovalFlowSource) => source.type === 'users' || source.type === 'groups';

export function draftOf(flow: ApprovalFlowSettings['flow']): FlowDraft {
    return { preset: flow.preset, steps: flow.steps.map((step) => newStep(step)) };
}

/** Switches the kind of flow and keeps what still fits, so that trying one out loses little. */
export function withPreset(draft: FlowDraft, preset: ApprovalPreset): FlowDraft {
    if (preset === draft.preset) return draft;
    if (preset === 'fixed_approvers') {
        const named = draft.steps.find((step) => step.sources.some(isNamed));
        return { preset, steps: [newStep(named && { ...named, sources: named.sources.filter(isNamed) })] };
    }
    if (preset === 'custom') return { preset, steps: draft.steps.length > 0 ? draft.steps : [newStep()] };
    return { preset, steps: (READY_MADE[preset] ?? []).map((step) => newStep(step)) };
}

export type StepProblem = 'nobody' | 'no_count' | 'too_few';

/** What stops a step from being saved, if anything. */
export function stepProblem(step: ApprovalFlowStep): StepProblem | null {
    if (step.sources.length === 0) return 'nobody';
    if (step.rule.mode === 'quorum' && step.rule.count < 1) return 'no_count';
    const [only, ...others] = step.sources;
    if (
        step.rule.mode === 'quorum' &&
        others.length === 0 &&
        only.type === 'users' &&
        (only.ids?.length ?? 0) < step.rule.count
    ) {
        return 'too_few';
    }
    return null;
}

export const hasSteps = (preset: ApprovalPreset) => preset === 'fixed_approvers' || preset === 'custom';

export function isReady(draft: FlowDraft): boolean {
    return !hasSteps(draft.preset) || draft.steps.every((step) => stepProblem(step) === null);
}

/** Names a step after whoever approves it when that is one role; the server numbers the others. */
function nameOf(step: ApprovalFlowStep): string | undefined {
    if (step.name && !isGeneratedStepName(step.name)) return step.name;
    if (step.sources.length !== 1) return undefined;
    return { submitter_team_lead: 'Team lead', subject_admins: 'Administrator', submitter_choice: 'Review' }[
        step.sources[0].type as string
    ];
}

/** The body to store. Ready-made flows bring their own steps. */
export function payloadOf({ preset, steps }: FlowDraft): { preset: ApprovalPreset; steps?: ApprovalFlowStep[] } {
    if (!hasSteps(preset)) return { preset };
    return {
        preset,
        steps: steps.map(({ rule, sources, name }) => ({ name: nameOf({ rule, sources, name }), rule, sources })),
    };
}
