import type { TranslationKey, useTranslation } from '@/i18n';

type Refusal = TranslationKey extends infer Key ? (Key extends `approvalRefusal.${infer Name}` ? Name : never) : never;
type Translate = ReturnType<typeof useTranslation>['t'];

/** What the server says when it refuses an approval action, by the translation that says the same. */
export const REFUSALS: Record<string, Refusal> = {
    'Someone other than the sender must approve this step.': 'notTheSender',
    'In this space, the person who sends a page for approval cannot review it.': 'notTheSenderInSpace',
    'Select at least one reviewer.': 'chooseReviewer',
    'Select at most 25 reviewers.': 'tooManyReviewers',
    'All reviewers must have permission to view this item.': 'cannotView',
    'All reviewers must belong to this organization.': 'notAMember',
    'External guests cannot be assigned as reviewers.': 'guest',
    'Suspended and agent accounts cannot be assigned as reviewers.': 'inactiveAccount',
    'Only project administrators can review a phase gate.': 'projectAdminsOnly',
    'Required approvals must be between 1 and the number of reviewers.': 'requiredCount',
    'The step needs at least as many reviewers as required approvals.': 'tooFewLeft',
    'Only reviewers who have not decided can be removed.': 'alreadyAnswered',
    'Only an administrator can remove a reviewer required by the approval flow.': 'adminRemoves',
    'Only an administrator can add reviewers to a step required by the approval flow.': 'adminAdds',
    'This step has already been completed.': 'stepDone',
    'You have already decided this step.': 'youAnswered',
    'You are not a reviewer of this step.': 'notReviewer',
    'You are not a reviewer of the current step.': 'notReviewer',
    'Only an assigned reviewer or an administrator can decide this approval.': 'notReviewer',
    'This approval request is already closed.': 'closed',
    'This account cannot decide approvals.': 'accountCannotDecide',
    'This person already reviews this step.': 'alreadyReviews',
    'The person who sent the request cannot take over a review of it.': 'senderCannotTakeOver',
    'This space requires approval before publishing. Send the page for approval first.': 'approvalFirst',
    'Publish this blog post before sharing it.': 'publishPostFirst',
    'This space does not require approval before publishing.': 'approvalNotNeeded',
    'Choose active members of this organization; guests and agents cannot approve.': 'activeMembers',
    'Choose groups of this organization.': 'organizationGroups',
    'A step has at most 25 reviewers. Choose fewer people.': 'fewerPeople',
    'This approval request is no longer open. Reload the page to see the current one.': 'noLongerOpen',
    'There is no active approval request for this page.': 'noActiveRequest',
    'The due date has already passed. Choose a later date.': 'dueDatePassed',
    'The approval flow has no such step.': 'flowChanged',
    'The approval flow already names who approves this step.': 'flowNamesApprover',
};

/** The same for refusals that name a step. */
export const STEP_REFUSALS: [RegExp, Refusal][] = [
    [/^The requester has no team lead\. Choose who approves step (\d+)\.$/, 'noTeamLead'],
    [/^The requester is the team lead\. Choose who else approves step (\d+)\.$/, 'youAreTeamLead'],
    [/^Nobody the flow names can approve step (\d+)\. Choose who approves it\.$/, 'nobodyFound'],
    [/^Step (\d+) needs \d+ more reviewer\(s\) to reach the required approvals\.$/, 'needsMore'],
    [/^Choose who approves step (\d+)\.$/, 'chooseForStep'],
    [/^Step (\d+) finds more than 25 people who can approve it\. /, 'stepTooLarge'],
    [/^Step (\d+) needs every administrator to approve, and there are more than 25\. /, 'stepNeedsAllAdmins'],
];

/** A refusal in the reader's language; one that is not known here is shown as the server wrote it. */
export function refusalText(message: string, t: Translate): string {
    const known = Object.hasOwn(REFUSALS, message) ? REFUSALS[message] : null;
    if (known) return t(`approvalRefusal.${known}`);
    for (const [pattern, key] of STEP_REFUSALS) {
        const match = pattern.exec(message);
        if (match) return t(`approvalRefusal.${key}`, { number: match[1] });
    }
    return message;
}
