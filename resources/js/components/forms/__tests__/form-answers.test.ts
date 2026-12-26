import { describe, expect, it } from 'vite-plus/test';
import type { FormSubmissionDto, ProjectFormDto } from '@/types/views';
import { answerText, orderedAnswers, responseRows } from '../formAnswers';
import { parseEmailDomains } from '../formDraft';

const names = {
    priorities: [{ id: 3, name: 'High' }],
    users: [{ id: 7, name: 'An' }],
    components: [
        { id: 1, name: 'API' },
        { id: 2, name: 'Web' },
    ],
    versions: [],
    customFields: [{ id: 9, name: 'Tester', field_type: 'user_picker' }],
} as unknown as Parameters<typeof answerText>[2];
const yesNo = { yes: 'Yes', no: 'No' };

const form = (id: number, keys: [string, string][]) =>
    ({
        id,
        title: `Form ${id}`,
        fields_config: keys.map(([field_key, label]) => ({ field_key, label })),
    }) as ProjectFormDto;
const response = (project_form_id: number, payload: Record<string, unknown>) =>
    ({
        project_form_id,
        payload,
        issue_key: 'P-1',
        channel: 'public',
        attachment_count: 0,
        created_at: 'now',
    }) as unknown as FormSubmissionDto;

describe('form answers', () => {
    it('shows names instead of ids and keeps ids that no longer exist visible', () => {
        expect(answerText('priority_id', 3, names, yesNo)).toBe('High');
        expect(answerText('component_ids', [1, 2, 5], names, yesNo)).toBe('API, Web, #5');
        expect(answerText('cf_9', 7, names, yesNo)).toBe('An');
        expect(answerText('cf_4', false, names, yesNo)).toBe('No');
        expect(answerText('priority_id', null, names, yesNo)).toBe('');
    });

    it('follows the form order and keeps answers to removed questions', () => {
        const asked = form(1, [
            ['summary', 'What happened?'],
            ['priority_id', 'Urgency'],
        ]);
        const answers = orderedAnswers(response(1, { old: 'x', priority_id: 3, summary: 'Down' }), asked);
        expect(answers.map((answer) => answer.label)).toEqual(['What happened?', 'Urgency', 'old']);
    });

    it('exports one column per question for one form and one answers column for several', () => {
        const forms = [form(1, [['summary', 'Title']]), form(2, [['summary', 'Need']])];
        const headers = { fixed: ['a', 'b', 'c', 'd', 'e', 'f', 'g'], answers: 'Answers' };
        const one = responseRows([response(1, { summary: 'Down' })], forms, names, yesNo, headers);
        expect(one[0].at(-1)).toBe('Title');
        expect(one[1].at(-1)).toBe('Down');
        const both = responseRows(
            [response(1, { summary: 'Down' }), response(2, { summary: 'Help' })],
            forms,
            names,
            yesNo,
            headers,
        );
        expect(both[0].at(-1)).toBe('Answers');
        expect(both[2].at(-1)).toBe('Need: Help');
    });

    it('reads email domains typed in any common form', () => {
        expect(parseEmailDomains('@Acme.com, me@b.vn; acme.com')).toEqual(['acme.com', 'b.vn']);
    });
});
