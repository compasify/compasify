import type { CustomFieldDto } from '../../types/search';
import type {
    FormulaColumnConfig,
    FormulaErrorCode,
    FormulaEvalResult,
    FormulaFormat,
    FormulaValue,
    TableIssueRowDto,
} from '../../types/views';

export type FormulaToken =
    | { kind: 'number'; value: number }
    | { kind: 'string'; value: string }
    | { kind: 'ident'; value: string }
    | { kind: 'field'; value: string }
    | { kind: 'op'; value: string }
    | { kind: 'paren'; value: '(' | ')' }
    | { kind: 'comma' };

export type FormulaAstNode =
    | { kind: 'literal'; value: FormulaValue }
    | { kind: 'field'; ref: string }
    | { kind: 'unary'; op: '-' | '+' | '!'; operand: FormulaAstNode }
    | {
          kind: 'binary';
          op: '+' | '-' | '*' | '/' | '%' | '==' | '!=' | '<' | '<=' | '>' | '>=' | '&&' | '||';
          left: FormulaAstNode;
          right: FormulaAstNode;
      }
    | { kind: 'call'; name: string; args: FormulaAstNode[] };

export interface FormulaContext {
    row: TableIssueRowDto;
    customFields?: CustomFieldDto[];
    rollupValues?: Record<string, FormulaValue>;
    formulaColumns?: FormulaColumnConfig[];
    formulaCache?: Map<string, FormulaEvalResult>;
    visiting?: Set<string>;
    today?: string;
}

export type FormulaParseResult =
    | { ok: true; ast: FormulaAstNode }
    | { ok: false; code: 'SYNTAX_ERROR'; message: string };

const AST_CACHE = new Map<string, FormulaParseResult>();

function fail(code: FormulaErrorCode, message: string): FormulaEvalResult {
    return { ok: false, code, message };
}

export function tokenizeFormula(expression: string): FormulaToken[] {
    const tokens: FormulaToken[] = [];
    let i = 0;
    const len = expression.length;

    while (i < len) {
        const ch = expression[i];
        if (/\s/.test(ch)) {
            i += 1;
            continue;
        }

        if (ch === '{') {
            const closeIdx = expression.indexOf('}', i + 1);
            if (closeIdx === -1) {
                throw new Error('Unterminated field reference "{"');
            }
            const ref = expression.slice(i + 1, closeIdx).trim();
            if (!ref) {
                throw new Error('Empty field reference "{}"');
            }
            tokens.push({ kind: 'field', value: ref });
            i = closeIdx + 1;
            continue;
        }

        if (ch === '"' || ch === "'") {
            const quote = ch;
            i += 1;
            let out = '';
            let closed = false;
            while (i < len) {
                const c = expression[i];
                if (c === '\\' && i + 1 < len) {
                    const next = expression[i + 1];
                    if (next === 'n') out += '\n';
                    else if (next === 't') out += '\t';
                    else out += next;
                    i += 2;
                    continue;
                }
                if (c === quote) {
                    closed = true;
                    i += 1;
                    break;
                }
                out += c;
                i += 1;
            }
            if (!closed) {
                throw new Error('Unterminated string literal');
            }
            tokens.push({ kind: 'string', value: out });
            continue;
        }

        if (/[0-9]/.test(ch) || (ch === '.' && i + 1 < len && /[0-9]/.test(expression[i + 1]))) {
            let start = i;
            let seenDot = ch === '.';
            i += 1;
            while (i < len) {
                const c = expression[i];
                if (/[0-9]/.test(c)) {
                    i += 1;
                } else if (c === '.' && !seenDot) {
                    seenDot = true;
                    i += 1;
                } else {
                    break;
                }
            }
            const num = Number(expression.slice(start, i));
            if (!Number.isFinite(num)) {
                throw new Error(`Invalid number literal at position ${start}`);
            }
            tokens.push({ kind: 'number', value: num });
            continue;
        }

        if (/[A-Za-z_]/.test(ch)) {
            const start = i;
            i += 1;
            while (i < len && /[A-Za-z0-9_.]/.test(expression[i])) {
                i += 1;
            }
            tokens.push({ kind: 'ident', value: expression.slice(start, i) });
            continue;
        }

        if (ch === '(' || ch === ')') {
            tokens.push({ kind: 'paren', value: ch });
            i += 1;
            continue;
        }

        if (ch === ',') {
            tokens.push({ kind: 'comma' });
            i += 1;
            continue;
        }

        const two = expression.slice(i, i + 2);
        if (two === '==' || two === '!=' || two === '<=' || two === '>=' || two === '&&' || two === '||') {
            tokens.push({ kind: 'op', value: two });
            i += 2;
            continue;
        }

        if (
            ch === '+' ||
            ch === '-' ||
            ch === '*' ||
            ch === '/' ||
            ch === '%' ||
            ch === '<' ||
            ch === '>' ||
            ch === '!'
        ) {
            tokens.push({ kind: 'op', value: ch });
            i += 1;
            continue;
        }

        throw new Error(`Unexpected character "${ch}" at position ${i}`);
    }

    return tokens;
}

export function parseFormula(expression: string): FormulaParseResult {
    const trimmed = expression.trim();
    if (!trimmed) {
        return { ok: false, code: 'SYNTAX_ERROR', message: 'Formula expression cannot be empty.' };
    }
    const cached = AST_CACHE.get(trimmed);
    if (cached) return cached;

    let result: FormulaParseResult;
    try {
        const tokens = tokenizeFormula(trimmed);
        if (tokens.length === 0) {
            result = { ok: false, code: 'SYNTAX_ERROR', message: 'Formula expression cannot be empty.' };
        } else {
            let pos = 0;

            const peek = (): FormulaToken | undefined => tokens[pos];
            const consume = (): FormulaToken | undefined => tokens[pos++];

            const parseOr = (): FormulaAstNode => {
                let left = parseAnd();
                while (peek()?.kind === 'op' && (peek() as { kind: 'op'; value: string }).value === '||') {
                    consume();
                    const right = parseAnd();
                    left = { kind: 'binary', op: '||', left, right };
                }
                return left;
            };

            const parseAnd = (): FormulaAstNode => {
                let left = parseEquality();
                while (peek()?.kind === 'op' && (peek() as { kind: 'op'; value: string }).value === '&&') {
                    consume();
                    const right = parseEquality();
                    left = { kind: 'binary', op: '&&', left, right };
                }
                return left;
            };

            const parseEquality = (): FormulaAstNode => {
                let left = parseComparison();
                while (peek()?.kind === 'op') {
                    const op = (peek() as { kind: 'op'; value: string }).value;
                    if (op !== '==' && op !== '!=') break;
                    consume();
                    const right = parseComparison();
                    left = { kind: 'binary', op, left, right };
                }
                return left;
            };

            const parseComparison = (): FormulaAstNode => {
                let left = parseAdditive();
                while (peek()?.kind === 'op') {
                    const op = (peek() as { kind: 'op'; value: string }).value;
                    if (op !== '<' && op !== '<=' && op !== '>' && op !== '>=') break;
                    consume();
                    const right = parseAdditive();
                    left = { kind: 'binary', op, left, right };
                }
                return left;
            };

            const parseAdditive = (): FormulaAstNode => {
                let left = parseMultiplicative();
                while (peek()?.kind === 'op') {
                    const op = (peek() as { kind: 'op'; value: string }).value;
                    if (op !== '+' && op !== '-') break;
                    consume();
                    const right = parseMultiplicative();
                    left = { kind: 'binary', op, left, right };
                }
                return left;
            };

            const parseMultiplicative = (): FormulaAstNode => {
                let left = parseUnary();
                while (peek()?.kind === 'op') {
                    const op = (peek() as { kind: 'op'; value: string }).value;
                    if (op !== '*' && op !== '/' && op !== '%') break;
                    consume();
                    const right = parseUnary();
                    left = { kind: 'binary', op, left, right };
                }
                return left;
            };

            const parseUnary = (): FormulaAstNode => {
                const tok = peek();
                if (tok?.kind === 'op' && (tok.value === '-' || tok.value === '+' || tok.value === '!')) {
                    consume();
                    return { kind: 'unary', op: tok.value, operand: parseUnary() };
                }
                return parsePrimary();
            };

            const parsePrimary = (): FormulaAstNode => {
                const tok = peek();
                if (!tok) {
                    throw new Error('Unexpected end of expression');
                }
                if (tok.kind === 'number' || tok.kind === 'string') {
                    consume();
                    return { kind: 'literal', value: tok.value };
                }
                if (tok.kind === 'field') {
                    consume();
                    return { kind: 'field', ref: tok.value };
                }
                if (tok.kind === 'paren' && tok.value === '(') {
                    consume();
                    const inner = parseOr();
                    const close = consume();
                    if (!close || close.kind !== 'paren' || close.value !== ')') {
                        throw new Error('Expected closing ")"');
                    }
                    return inner;
                }
                if (tok.kind === 'ident') {
                    consume();
                    const next = peek();
                    if (next?.kind === 'paren' && next.value === '(') {
                        consume();
                        const args: FormulaAstNode[] = [];
                        if (
                            !(peek()?.kind === 'paren' && (peek() as { kind: 'paren'; value: '(' | ')' }).value === ')')
                        ) {
                            while (true) {
                                args.push(parseOr());
                                if (peek()?.kind === 'comma') {
                                    consume();
                                    continue;
                                }
                                break;
                            }
                        }
                        const close = consume();
                        if (!close || close.kind !== 'paren' || close.value !== ')') {
                            throw new Error(`Expected ")" after arguments to ${tok.value}`);
                        }
                        return { kind: 'call', name: tok.value.toUpperCase(), args };
                    }

                    const upper = tok.value.toUpperCase();
                    if (upper === 'TRUE') return { kind: 'literal', value: true };
                    if (upper === 'FALSE') return { kind: 'literal', value: false };
                    if (upper === 'NULL') return { kind: 'literal', value: null };
                    throw new Error(`Unknown identifier "${tok.value}". Wrap field names in {braces}.`);
                }

                throw new Error('Unexpected token in expression');
            };

            const ast = parseOr();
            if (pos < tokens.length) {
                throw new Error('Unexpected trailing tokens in expression');
            }
            result = { ok: true, ast };
        }
    } catch (err) {
        result = {
            ok: false,
            code: 'SYNTAX_ERROR',
            message: err instanceof Error ? err.message : 'Invalid formula syntax',
        };
    }

    if (AST_CACHE.size > 500) {
        AST_CACHE.clear();
    }
    AST_CACHE.set(trimmed, result);
    return result;
}

export function validateFormulaExpression(expression: string): { valid: boolean; error?: string } {
    if (expression.length > 500) {
        return { valid: false, error: 'Expression exceeds 500 characters.' };
    }
    const parsed = parseFormula(expression);
    if (!parsed.ok) {
        return { valid: false, error: parsed.message };
    }
    return { valid: true };
}

function toFormulaValue(raw: unknown): FormulaValue {
    if (raw === null || raw === undefined) return null;
    if (typeof raw === 'number') return Number.isFinite(raw) ? raw : null;
    if (typeof raw === 'boolean' || typeof raw === 'string') return raw;
    if (Array.isArray(raw)) return raw.map(String).join(', ');
    return JSON.stringify(raw);
}

function toNumber(val: FormulaValue): { ok: true; value: number } | { ok: false; err: FormulaEvalResult } {
    if (val === null) return { ok: true, value: 0 };
    if (typeof val === 'number') return { ok: true, value: Number.isFinite(val) ? val : 0 };
    if (typeof val === 'boolean') return { ok: true, value: val ? 1 : 0 };
    if (typeof val === 'string') {
        const trimmed = val.trim();
        if (!trimmed) return { ok: true, value: 0 };
        const n = Number(trimmed);
        if (Number.isFinite(n)) return { ok: true, value: n };
    }
    return { ok: false, err: fail('TYPE_ERROR', `Expected number, got "${String(val)}"`) };
}

function toBoolean(val: FormulaValue): boolean {
    if (val === null) return false;
    if (typeof val === 'boolean') return val;
    if (typeof val === 'number') return val !== 0;
    if (typeof val === 'string') return val.length > 0 && val.toLowerCase() !== 'false' && val !== '0';
    return Boolean(val);
}

function parseUtcDayMs(val: FormulaValue): number | null {
    if (val === null || val === undefined || val === '') return null;
    const str = String(val).trim();
    const isoMatch = /^(\d{4})-(\d{2})-(\d{2})/.exec(str);
    if (isoMatch) {
        const year = Number(isoMatch[1]);
        const month = Number(isoMatch[2]) - 1;
        const day = Number(isoMatch[3]);
        return Date.UTC(year, month, day);
    }
    const ms = Date.parse(str);
    if (Number.isNaN(ms)) return null;
    const d = new Date(ms);
    return Date.UTC(d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate());
}

function getTodayIso(ctx: FormulaContext): string {
    if (ctx.today) return ctx.today;
    const now = new Date();
    const y = now.getUTCFullYear();
    const m = String(now.getUTCMonth() + 1).padStart(2, '0');
    const d = String(now.getUTCDate()).padStart(2, '0');
    return `${y}-${m}-${d}`;
}

function resolveFieldRef(ref: string, ctx: FormulaContext): FormulaEvalResult {
    const row = ctx.row;

    switch (ref) {
        case 'story_points':
            return { ok: true, value: row.story_points ?? null };
        case 'original_estimate_minutes':
            return { ok: true, value: row.original_estimate_minutes ?? null };
        case 'remaining_estimate_minutes':
            return { ok: true, value: row.remaining_estimate_minutes ?? null };
        case 'time_spent_minutes':
            return { ok: true, value: row.time_spent_minutes ?? 0 };
        case 'start_date':
            return { ok: true, value: row.start_date ?? null };
        case 'due_date':
            return { ok: true, value: row.due_date ?? null };
        case 'created_at':
            return { ok: true, value: row.created_at ?? null };
        case 'updated_at':
            return { ok: true, value: row.updated_at ?? null };
        case 'status':
            return { ok: true, value: row.status?.name ?? null };
        case 'status_category':
            return { ok: true, value: row.status?.category ?? null };
        case 'priority':
            return { ok: true, value: row.priority?.name ?? null };
        case 'priority_rank':
            return { ok: true, value: row.priority?.rank ?? null };
        case 'issue_type':
            return { ok: true, value: row.issue_type?.name ?? null };
        case 'assignee':
            return { ok: true, value: row.assignee?.name ?? null };
        case 'team':
            return { ok: true, value: row.team?.name ?? null };
        case 'sprint':
            return { ok: true, value: row.sprint?.name ?? null };
        case 'summary':
            return { ok: true, value: row.summary ?? null };
        case 'key':
            return { ok: true, value: row.key ?? null };
        case 'is_flagged':
            return { ok: true, value: Boolean(row.is_flagged) };
        default:
            break;
    }

    if (ref.startsWith('cf_')) {
        const idNum = Number(ref.slice(3));
        if (Number.isInteger(idNum) && idNum > 0) {
            const cfValues = row.custom_fields ?? {};
            if (ctx.customFields) {
                const exists = ctx.customFields.some((c) => c.id === idNum);
                if (exists || ref in cfValues) {
                    return { ok: true, value: toFormulaValue(cfValues[ref]) };
                }
                return fail('UNKNOWN_FIELD', `Unknown custom field "${ref}"`);
            }
            if (ref in cfValues) {
                return { ok: true, value: toFormulaValue(cfValues[ref]) };
            }
            return fail('UNKNOWN_FIELD', `Unknown custom field "${ref}"`);
        }
    }

    if (ref.startsWith('custom.')) {
        const key = ref.slice('custom.'.length);
        const cfValues = row.custom_fields ?? {};
        if (ctx.customFields) {
            const cf = ctx.customFields.find((c) => c.field_key === key || c.name === key);
            if (cf) {
                const raw = cfValues[`cf_${cf.id}`] ?? cfValues[key];
                return { ok: true, value: toFormulaValue(raw) };
            }
        }
        if (key in cfValues) {
            return { ok: true, value: toFormulaValue(cfValues[key]) };
        }
        const nestedCustom = cfValues.custom;
        if (nestedCustom && typeof nestedCustom === 'object' && !Array.isArray(nestedCustom)) {
            const nestedMap = nestedCustom as Record<string, unknown>;
            if (key in nestedMap) {
                return { ok: true, value: toFormulaValue(nestedMap[key]) };
            }
        }
        return fail('UNKNOWN_FIELD', `Unknown custom field "${ref}"`);
    }

    if (ref.startsWith('rollup.')) {
        const key = ref.slice('rollup.'.length);
        if (ctx.rollupValues && key in ctx.rollupValues) {
            return { ok: true, value: ctx.rollupValues[key] ?? null };
        }
        return fail('UNKNOWN_FIELD', `Unknown roll-up field "${ref}"`);
    }

    if (ref.startsWith('formula.')) {
        const key = ref.slice('formula.'.length);
        const target = ctx.formulaColumns?.find((c) => c.key === key);
        if (!target) {
            return fail('UNKNOWN_FIELD', `Unknown formula column "${ref}"`);
        }
        const visiting = ctx.visiting ?? new Set<string>();
        if (visiting.has(key)) {
            return fail('CYCLE', `Cyclic formula reference involving "${key}"`);
        }
        const cache = ctx.formulaCache;
        if (cache?.has(key)) {
            return cache.get(key)!;
        }
        visiting.add(key);
        const res = evaluateFormula(target.expression, {
            ...ctx,
            visiting,
        });
        visiting.delete(key);
        cache?.set(key, res);
        return res;
    }

    return fail('UNKNOWN_FIELD', `Unknown field "{${ref}}"`);
}

function compareValues(a: FormulaValue, b: FormulaValue): number {
    if (a === null && b === null) return 0;
    if (a === null) return -1;
    if (b === null) return 1;
    if (typeof a === 'number' && typeof b === 'number') {
        return a < b ? -1 : a > b ? 1 : 0;
    }
    if (typeof a === 'boolean' && typeof b === 'boolean') {
        return a === b ? 0 : a ? 1 : -1;
    }
    const na = Number(a);
    const nb = Number(b);
    if (
        typeof a !== 'boolean' &&
        typeof b !== 'boolean' &&
        String(a).trim() !== '' &&
        String(b).trim() !== '' &&
        Number.isFinite(na) &&
        Number.isFinite(nb)
    ) {
        return na < nb ? -1 : na > nb ? 1 : 0;
    }
    const sa = String(a);
    const sb = String(b);
    return sa < sb ? -1 : sa > sb ? 1 : 0;
}

function equalValues(a: FormulaValue, b: FormulaValue): boolean {
    if (a === null || b === null) return a === b;
    if (typeof a === 'number' && typeof b === 'number') return a === b;
    if (typeof a === 'boolean' && typeof b === 'boolean') return a === b;
    return String(a) === String(b);
}

export function evaluateFormulaAst(ast: FormulaAstNode, ctx: FormulaContext): FormulaEvalResult {
    switch (ast.kind) {
        case 'literal':
            return { ok: true, value: ast.value };

        case 'field':
            return resolveFieldRef(ast.ref, ctx);

        case 'unary': {
            const inner = evaluateFormulaAst(ast.operand, ctx);
            if (!inner.ok) return inner;
            if (ast.op === '!') {
                return { ok: true, value: !toBoolean(inner.value) };
            }
            const num = toNumber(inner.value);
            if (!num.ok) return num.err;
            return { ok: true, value: ast.op === '-' ? -num.value : num.value };
        }

        case 'binary': {
            if (ast.op === '&&') {
                const l = evaluateFormulaAst(ast.left, ctx);
                if (!l.ok) return l;
                if (!toBoolean(l.value)) return { ok: true, value: false };
                const r = evaluateFormulaAst(ast.right, ctx);
                if (!r.ok) return r;
                return { ok: true, value: toBoolean(r.value) };
            }
            if (ast.op === '||') {
                const l = evaluateFormulaAst(ast.left, ctx);
                if (!l.ok) return l;
                if (toBoolean(l.value)) return { ok: true, value: true };
                const r = evaluateFormulaAst(ast.right, ctx);
                if (!r.ok) return r;
                return { ok: true, value: toBoolean(r.value) };
            }

            const l = evaluateFormulaAst(ast.left, ctx);
            if (!l.ok) return l;
            const r = evaluateFormulaAst(ast.right, ctx);
            if (!r.ok) return r;

            if (ast.op === '==') return { ok: true, value: equalValues(l.value, r.value) };
            if (ast.op === '!=') return { ok: true, value: !equalValues(l.value, r.value) };
            if (ast.op === '<') return { ok: true, value: compareValues(l.value, r.value) < 0 };
            if (ast.op === '<=') return { ok: true, value: compareValues(l.value, r.value) <= 0 };
            if (ast.op === '>') return { ok: true, value: compareValues(l.value, r.value) > 0 };
            if (ast.op === '>=') return { ok: true, value: compareValues(l.value, r.value) >= 0 };

            if (ast.op === '+' && (typeof l.value === 'string' || typeof r.value === 'string')) {
                const ls = l.value === null ? '' : String(l.value);
                const rs = r.value === null ? '' : String(r.value);
                return { ok: true, value: ls + rs };
            }

            const ln = toNumber(l.value);
            if (!ln.ok) return ln.err;
            const rn = toNumber(r.value);
            if (!rn.ok) return rn.err;

            if (ast.op === '+') return { ok: true, value: ln.value + rn.value };
            if (ast.op === '-') return { ok: true, value: ln.value - rn.value };
            if (ast.op === '*') return { ok: true, value: ln.value * rn.value };
            if (ast.op === '/') {
                if (rn.value === 0) {
                    return fail('DIV_ZERO', 'Division by zero');
                }
                return { ok: true, value: ln.value / rn.value };
            }
            if (ast.op === '%') {
                if (rn.value === 0) {
                    return fail('DIV_ZERO', 'Modulo by zero');
                }
                return { ok: true, value: ln.value % rn.value };
            }
            return fail('SYNTAX_ERROR', 'Unsupported operator');
        }

        case 'call':
            return evaluateCall(ast.name, ast.args, ctx);
    }
}

function evaluateCall(name: string, argNodes: FormulaAstNode[], ctx: FormulaContext): FormulaEvalResult {
    if (name === 'IF') {
        if (argNodes.length < 2 || argNodes.length > 3) {
            return fail('SYNTAX_ERROR', 'IF() expects 2 or 3 arguments');
        }
        const cond = evaluateFormulaAst(argNodes[0], ctx);
        if (!cond.ok) return cond;
        if (toBoolean(cond.value)) {
            return evaluateFormulaAst(argNodes[1], ctx);
        }
        if (argNodes.length === 3) {
            return evaluateFormulaAst(argNodes[2], ctx);
        }
        return { ok: true, value: null };
    }

    if (name === 'TODAY') {
        return { ok: true, value: getTodayIso(ctx) };
    }

    const args: FormulaValue[] = [];
    for (const node of argNodes) {
        const res = evaluateFormulaAst(node, ctx);
        if (!res.ok) return res;
        args.push(res.value);
    }

    switch (name) {
        case 'ROUND': {
            if (args.length < 1 || args.length > 2) {
                return fail('SYNTAX_ERROR', 'ROUND() expects 1 or 2 arguments');
            }
            if (args[0] === null) return { ok: true, value: null };
            const n = toNumber(args[0]);
            if (!n.ok) return n.err;
            const d = args.length === 2 ? toNumber(args[1]) : { ok: true as const, value: 0 };
            if (!d.ok) return d.err;
            const factor = 10 ** Math.max(0, Math.min(10, Math.trunc(d.value)));
            return { ok: true, value: Math.round(n.value * factor) / factor };
        }
        case 'FLOOR': {
            if (args.length !== 1) return fail('SYNTAX_ERROR', 'FLOOR() expects 1 argument');
            if (args[0] === null) return { ok: true, value: null };
            const n = toNumber(args[0]);
            if (!n.ok) return n.err;
            return { ok: true, value: Math.floor(n.value) };
        }
        case 'CEIL': {
            if (args.length !== 1) return fail('SYNTAX_ERROR', 'CEIL() expects 1 argument');
            if (args[0] === null) return { ok: true, value: null };
            const n = toNumber(args[0]);
            if (!n.ok) return n.err;
            return { ok: true, value: Math.ceil(n.value) };
        }
        case 'ABS': {
            if (args.length !== 1) return fail('SYNTAX_ERROR', 'ABS() expects 1 argument');
            if (args[0] === null) return { ok: true, value: null };
            const n = toNumber(args[0]);
            if (!n.ok) return n.err;
            return { ok: true, value: Math.abs(n.value) };
        }
        case 'SUM': {
            let total = 0;
            for (const a of args) {
                if (a === null) continue;
                const n = toNumber(a);
                if (!n.ok) return n.err;
                total += n.value;
            }
            return { ok: true, value: total };
        }
        case 'AVG': {
            let total = 0;
            let count = 0;
            for (const a of args) {
                if (a === null) continue;
                const n = toNumber(a);
                if (!n.ok) return n.err;
                total += n.value;
                count += 1;
            }
            return { ok: true, value: count === 0 ? null : total / count };
        }
        case 'MIN': {
            const nums: number[] = [];
            for (const a of args) {
                if (a === null) continue;
                const n = toNumber(a);
                if (!n.ok) return n.err;
                nums.push(n.value);
            }
            return { ok: true, value: nums.length === 0 ? null : Math.min(...nums) };
        }
        case 'MAX': {
            const nums: number[] = [];
            for (const a of args) {
                if (a === null) continue;
                const n = toNumber(a);
                if (!n.ok) return n.err;
                nums.push(n.value);
            }
            return { ok: true, value: nums.length === 0 ? null : Math.max(...nums) };
        }
        case 'COALESCE': {
            for (const a of args) {
                if (a !== null && a !== undefined && a !== '') {
                    return { ok: true, value: a };
                }
            }
            return { ok: true, value: null };
        }
        case 'CONCAT': {
            return {
                ok: true,
                value: args.map((a) => (a === null ? '' : String(a))).join(''),
            };
        }
        case 'UPPER': {
            if (args.length !== 1) return fail('SYNTAX_ERROR', 'UPPER() expects 1 argument');
            return { ok: true, value: args[0] === null ? '' : String(args[0]).toUpperCase() };
        }
        case 'LOWER': {
            if (args.length !== 1) return fail('SYNTAX_ERROR', 'LOWER() expects 1 argument');
            return { ok: true, value: args[0] === null ? '' : String(args[0]).toLowerCase() };
        }
        case 'LEN': {
            if (args.length !== 1) return fail('SYNTAX_ERROR', 'LEN() expects 1 argument');
            return { ok: true, value: args[0] === null ? 0 : String(args[0]).length };
        }
        case 'CONTAINS': {
            if (args.length !== 2) return fail('SYNTAX_ERROR', 'CONTAINS() expects 2 arguments');
            const haystack = args[0] === null ? '' : String(args[0]);
            const needle = args[1] === null ? '' : String(args[1]);
            return { ok: true, value: haystack.includes(needle) };
        }
        case 'DAYS_BETWEEN': {
            if (args.length !== 2) return fail('SYNTAX_ERROR', 'DAYS_BETWEEN() expects 2 arguments');
            const ms1 = parseUtcDayMs(args[0]);
            const ms2 = parseUtcDayMs(args[1]);
            if (ms1 === null || ms2 === null) return { ok: true, value: null };
            return { ok: true, value: Math.round((ms2 - ms1) / 86_400_000) };
        }
        case 'IS_EMPTY': {
            if (args.length !== 1) return fail('SYNTAX_ERROR', 'IS_EMPTY() expects 1 argument');
            const v = args[0];
            return { ok: true, value: v === null || v === undefined || v === '' };
        }
        default:
            return fail('SYNTAX_ERROR', `Unknown function "${name}()"`);
    }
}

export function evaluateFormula(expression: string, ctx: FormulaContext): FormulaEvalResult {
    const parsed = parseFormula(expression);
    if (!parsed.ok) {
        return fail('SYNTAX_ERROR', parsed.message);
    }
    return evaluateFormulaAst(parsed.ast, ctx);
}

export function evaluateFormulaColumn(column: FormulaColumnConfig, ctx: FormulaContext): FormulaEvalResult {
    const cache = ctx.formulaCache;
    if (cache?.has(column.key)) {
        return cache.get(column.key)!;
    }
    const visiting = ctx.visiting ?? new Set<string>();
    if (visiting.has(column.key)) {
        return fail('CYCLE', `Cyclic formula reference involving "${column.key}"`);
    }
    visiting.add(column.key);
    const res = evaluateFormula(column.expression, {
        ...ctx,
        visiting,
    });
    visiting.delete(column.key);
    cache?.set(column.key, res);
    return res;
}

export function evaluateAllFormulaColumns(
    row: TableIssueRowDto,
    formulaColumns: FormulaColumnConfig[],
    rollupValues?: Record<string, FormulaValue>,
    customFields?: CustomFieldDto[],
    today?: string,
): Record<string, FormulaEvalResult> {
    const cache = new Map<string, FormulaEvalResult>();
    const results: Record<string, FormulaEvalResult> = {};
    for (const col of formulaColumns) {
        const res = evaluateFormulaColumn(col, {
            row,
            customFields,
            rollupValues,
            formulaColumns,
            formulaCache: cache,
            visiting: new Set<string>(),
            today,
        });
        results[col.key] = res;
    }
    return results;
}

export function formatFormulaErrorBadge(code: FormulaErrorCode): string {
    switch (code) {
        case 'DIV_ZERO':
            return '#DIV/0!';
        case 'CYCLE':
            return '#CYCLE!';
        case 'UNKNOWN_FIELD':
            return '#FIELD!';
        case 'SYNTAX_ERROR':
        case 'TYPE_ERROR':
            return '#ERR!';
    }
}

export function formatFormulaValue(result: FormulaEvalResult, format: FormulaFormat = 'number'): string {
    if (!result.ok) {
        return formatFormulaErrorBadge(result.code);
    }
    const v = result.value;
    if (v === null || v === undefined || v === '') return '—';
    if (format === 'boolean') {
        return toBoolean(v) ? 'true' : 'false';
    }
    if (format === 'percent') {
        const n = typeof v === 'number' ? v : Number(v);
        if (Number.isFinite(n)) {
            return `${Math.round(n * 10) / 10}%`;
        }
    }
    if (format === 'currency') {
        const n = typeof v === 'number' ? v : Number(v);
        if (Number.isFinite(n)) {
            return `$${n.toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`;
        }
    }
    if (format === 'number' && typeof v === 'number') {
        return Number.isInteger(v) ? String(v) : String(Math.round(v * 100) / 100);
    }
    return String(v);
}
