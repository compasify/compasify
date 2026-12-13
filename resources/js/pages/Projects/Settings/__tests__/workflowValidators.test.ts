import { describe, expect, it } from 'vite-plus/test';
import {
    editableRules,
    initialTransition,
    removeInvalidRule,
    requiresField,
    toggleRequiredField,
} from '../workflowValidators';

describe('legacy workflow repairs', () => {
    it('shows a singular requirement and lets the admin switch it off and back on', () => {
        const legacy = [{ type: 'required_field', field: 'resolution_id' }];
        expect(requiresField(legacy, 'resolution_id')).toBe(true);
        expect(requiresField(legacy, 'team_id')).toBe(false);
        const optional = toggleRequiredField(legacy, 'resolution_id');
        expect(optional).toEqual([]);
        expect(requiresField(toggleRequiredField(optional, 'resolution_id'), 'resolution_id')).toBe(true);
    });

    it('removes all requirements for only the selected field across mixed rule formats', () => {
        const other = { type: 'required_field', field: 'priority_id' };
        const gate = { type: 'handoff', version: 1, outputs: ['spec'] };
        const comment = { type: 'require_comment' };
        const group = { type: 'required_fields', fields: ['due_date', 'team_id'], label: 'Delivery' };
        const rules = [other, { type: 'required_field', field: 'due_date' }, gate, group, comment];
        const next = toggleRequiredField(rules, 'due_date');
        expect(next).toEqual([other, gate, { ...group, fields: ['team_id'] }, comment]);
        expect(requiresField(next, 'due_date')).toBe(false);
        expect(group.fields).toEqual(['due_date', 'team_id']);
    });

    it('opens the first blocked transition for inspection even when a valid route comes first', () => {
        const valid = { validators: [] };
        const blocked = { validators: null, validator_errors: [{ index: null, message: 'Not an array' }] };
        expect(initialTransition([valid, blocked, blocked])).toBe(1);
        expect(initialTransition([valid])).toBe(0);
        expect(initialTransition([])).toBeNull();
    });

    it('only removes the selected invalid rule and retains all unrelated gates', () => {
        const handoff = { type: 'handoff', version: 1, outputs: ['spec'] };
        const comment = { type: 'require_comment' };
        const raw = {
            validators: [null, handoff, { type: 'legacy' }, comment],
            validator_errors: [
                { index: 0, message: 'Invalid' },
                { index: 2, message: 'Unknown' },
            ],
        };
        expect(removeInvalidRule(raw, 1)).toBe(raw);
        const draft = removeInvalidRule(raw, 0);
        expect(draft.validator_errors[0].index).toBe(1);
        expect(editableRules(draft)).toEqual([]);
        expect(editableRules(removeInvalidRule(draft, 1))).toEqual([handoff, comment]);
        expect(raw.validators).toHaveLength(4);
    });

    it('retains malformed containers until explicitly removed', () => {
        const raw = { validators: { legacy: true }, validator_errors: [{ index: null, message: 'Not an array' }] };
        expect(editableRules(raw)).toEqual([]);
        expect(removeInvalidRule(raw, 0)).toBe(raw);
        expect(removeInvalidRule(raw, null)).toEqual({ validators: [], validator_errors: [] });
    });
});
