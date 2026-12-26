import type { CsvCell } from '@/lib/csv';
import type { FormSubmissionDto, ProjectFormDto } from '@/types/views';
import type { FormMetadata } from './FormFieldCard';
import { isPeopleField } from './formFields';

type AnswerNames = Pick<FormMetadata, 'priorities' | 'users' | 'components' | 'versions' | 'customFields'>;

function plainText(value: unknown): string {
    if (value == null) return '';
    if (Array.isArray(value)) return value.map(plainText).filter(Boolean).join(', ');
    if (typeof value === 'object') return JSON.stringify(value);
    return String(value as string | number | boolean);
}

/** An answer as people read it: ids become names, and an id that no longer exists stays visible as `#id`. */
export function answerText(
    key: string,
    value: unknown,
    names: AnswerNames,
    boolLabels: { yes: string; no: string },
): string {
    if (typeof value === 'boolean') return value ? boolLabels.yes : boolLabels.no;
    const custom = names.customFields.find((field) => `cf_${field.id}` === key);
    const source =
        key === 'priority_id'
            ? names.priorities
            : key === 'component_ids'
              ? names.components
              : key === 'fix_version_ids'
                ? names.versions
                : key === 'assignee_id' || (custom && isPeopleField(custom.field_type))
                  ? names.users
                  : null;
    if (!source || value == null || value === '') return plainText(value);
    return (Array.isArray(value) ? value : [value])
        .map((id) => source.find((item) => item.id === Number(id))?.name ?? `#${plainText(id)}`)
        .join(', ');
}

/** Answers in the order the form asks them, then answers to questions the form no longer has. */
export function orderedAnswers(submission: FormSubmissionDto, form?: ProjectFormDto) {
    const payload = submission.payload ?? {};
    const asked = (form?.fields_config ?? []).filter((field) => field.field_key in payload);
    const known = new Set(asked.map((field) => field.field_key));
    return [
        ...asked.map((field) => ({ key: field.field_key, label: field.label, value: payload[field.field_key] })),
        ...Object.entries(payload)
            .filter(([key]) => !known.has(key))
            .map(([key, value]) => ({ key, label: key, value })),
    ];
}

/** One row per response. A single form gets one column per question; several forms share one answers column. */
export function responseRows(
    submissions: FormSubmissionDto[],
    forms: ProjectFormDto[],
    names: AnswerNames,
    boolLabels: { yes: string; no: string },
    headers: { fixed: string[]; answers: string },
): CsvCell[][] {
    const formOf = (submission: FormSubmissionDto) => forms.find((form) => form.id === submission.project_form_id);
    const formIds = new Set(submissions.map((submission) => submission.project_form_id));
    const columns = new Map<string, string>();
    if (formIds.size === 1) {
        for (const submission of submissions) {
            for (const answer of orderedAnswers(submission, formOf(submission))) columns.set(answer.key, answer.label);
        }
    }
    const rows = submissions.map((submission) => {
        const answers = orderedAnswers(submission, formOf(submission)).map((answer) => ({
            ...answer,
            text: answerText(answer.key, answer.value, names, boolLabels),
        }));
        return [
            submission.issue_key,
            formOf(submission)?.title ?? `#${submission.project_form_id}`,
            submission.channel,
            submission.submitter_name,
            submission.submitter_email,
            submission.attachment_count,
            submission.created_at,
            ...(formIds.size === 1
                ? [...columns.keys()].map((key) => answers.find((answer) => answer.key === key)?.text)
                : [answers.map((answer) => `${answer.label}: ${answer.text}`).join('\n')]),
        ];
    });
    return [[...headers.fixed, ...(formIds.size === 1 ? columns.values() : [headers.answers])], ...rows];
}
