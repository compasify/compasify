import type { useTranslation } from '@/i18n';
import type { ApprovalRule } from '@/types/approvals';

type Translate = ReturnType<typeof useTranslation>['t'];

const NUMBERED = /^Step (\d+)$/;

/** Whether a step carries a name the server or this app gave it, instead of someone's own words. */
export function isGeneratedStepName(name: string): boolean {
    return NUMBERED.test(name) || ['Review', 'Team lead', 'Administrator'].includes(name);
}

/** A step's name as people read it. Names the server gives by default are stored in English. */
export function stepName(name: string, t: Translate): string {
    const numbered = NUMBERED.exec(name);
    if (numbered) return t('approvalReview.stepNumber', { number: numbered[1] });
    if (name === 'Review') return t('approvalReview.stepReview');
    if (name === 'Team lead') return t('approvalReview.stepTeamLead');
    if (name === 'Administrator') return t('approvalReview.stepAdmin');
    return name;
}

/** The step's heading in a list: numbered when there are several, without saying the number twice. */
export function stepHeading(name: string, number: number, total: number, t: Translate): string {
    if (NUMBERED.test(name)) return t('approvalReview.stepNumber', { number });
    return total > 1 ? `${number}. ${stepName(name, t)}` : stepName(name, t);
}

export function ruleLabel(mode: ApprovalRule, count: number, t: Translate): string {
    if (mode === 'any') return t('approvalReview.ruleAny');
    if (mode === 'quorum') return t('approvalReview.ruleCount', { count });
    return t('approvalReview.ruleAll');
}

export function approvalTypeLabel(entityType: string, t: Translate): string {
    return (
        {
            page: t('approvalInbox.typePage'),
            issue: t('governanceHub.typeIssue'),
            attachment: t('governanceHub.typeAttachment'),
            change_request: t('governanceHub.typeChangeRequest'),
            phase_gate: t('governanceHub.typePhaseGate'),
            budget: t('governanceHub.typeBudget'),
        }[entityType] ?? entityType
    );
}
