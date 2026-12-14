import type { WorkflowTransitionDto } from '@/types/board';

type Rules = Pick<WorkflowTransitionDto, 'validators' | 'validator_errors'>;

export function initialTransition(transitions: Rules[]): number | null {
    if (!transitions.length) return null;
    const invalid = transitions.findIndex((transition) => transition.validator_errors?.length);
    return invalid < 0 ? 0 : invalid;
}

export function editableRules(transition: Rules): Record<string, unknown>[] {
    if (transition.validator_errors?.length || !Array.isArray(transition.validators)) return [];
    return transition.validators;
}

type Validator = Record<string, unknown>;

export function requiresField(rules: Validator[], field: string): boolean {
    return rules.some(
        (rule) =>
            (rule.type === 'required_field' && rule.field === field) ||
            (rule.type === 'required_fields' && Array.isArray(rule.fields) && rule.fields.includes(field)),
    );
}

export function toggleRequiredField(rules: Validator[], field: string): Validator[] {
    if (!requiresField(rules, field)) return [...rules, { type: 'required_fields', fields: [field] }];
    return rules.flatMap((rule) => {
        if (rule.type === 'required_field' && rule.field === field) return [];
        if (rule.type !== 'required_fields' || !Array.isArray(rule.fields) || !rule.fields.includes(field))
            return [rule];
        const fields = rule.fields.filter((value) => value !== field);
        return fields.length ? [{ ...rule, fields }] : [];
    });
}

export function removeInvalidRule<T extends Rules>(transition: T, index: number | null): T {
    const errors = transition.validator_errors ?? [];
    if (!errors.some((error) => error.index === index)) return transition;
    if (index === null) return { ...transition, validators: [], validator_errors: [] };
    if (!Array.isArray(transition.validators)) return transition;
    return {
        ...transition,
        validators: transition.validators.filter((_, i) => i !== index),
        validator_errors: errors
            .filter((error) => error.index !== index)
            .map((error) =>
                error.index !== null && error.index > index ? { ...error, index: error.index - 1 } : error,
            ),
    };
}
