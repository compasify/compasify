import { AlertCircle, CheckCircle2, Code2, ListFilter, Search, X } from 'lucide-react';
import { type KeyboardEvent, useEffect, useMemo, useRef, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import type { AutocompleteSchemaDto, CqlSuggestion, NavigatorMetadataDto } from '@/types/search';

interface CqlSearchBarProps {
    value: string;
    onChange: (cql: string) => void;
    onSubmit: (cql: string) => void;
    metadata: NavigatorMetadataDto;
    schema?: AutocompleteSchemaDto | null;
    serverError?: string | null;
}

interface HighlightToken {
    text: string;
    kind: 'keyword' | 'operator' | 'string' | 'function' | 'field' | 'plain';
}

function tokenizeCql(input: string): HighlightToken[] {
    if (!input) return [];
    const tokens: HighlightToken[] = [];
    const regex =
        /("(?:\\.|[^"])*"|'(?:\\.|[^'])*'|\b(?:ORDER\s+BY|AND|OR|NOT|IN|NOT\s+IN|IS\s+EMPTY|IS\s+NOT\s+EMPTY|IS|WAS\s+NOT\s+IN|WAS\s+IN|WAS\s+NOT|WAS|CHANGED|FROM|TO|AFTER|BEFORE|DURING|BY|ASC|DESC|EMPTY|NULL)\b|[a-zA-Z_][a-zA-Z0-9_]*\(\)|cf\[\d+\]|!~|!=|>=|<=|=|~|>|<|[(),])/gi;
    let lastIndex = 0;
    let match: RegExpExecArray | null;
    while ((match = regex.exec(input)) !== null) {
        if (match.index > lastIndex) {
            tokens.push({ text: input.slice(lastIndex, match.index), kind: 'plain' });
        }
        const raw = match[0];
        let kind: HighlightToken['kind'] = 'plain';
        if (raw.startsWith('"') || raw.startsWith("'")) {
            kind = 'string';
        } else if (raw.endsWith('()')) {
            kind = 'function';
        } else if (raw.toLowerCase().startsWith('cf[')) {
            kind = 'field';
        } else if (/^(!~|!=|>=|<=|=|~|>|<)$/.test(raw)) {
            kind = 'operator';
        } else if (/^[(),]$/.test(raw)) {
            kind = 'plain';
        } else {
            kind = 'keyword';
        }
        tokens.push({ text: raw, kind });
        lastIndex = regex.lastIndex;
    }
    if (lastIndex < input.length) {
        tokens.push({ text: input.slice(lastIndex), kind: 'plain' });
    }
    return tokens;
}

function tokenClassName(kind: HighlightToken['kind']): string {
    switch (kind) {
        case 'keyword':
            return 'font-semibold text-blue-600 dark:text-blue-400';
        case 'operator':
            return 'font-semibold text-purple-600 dark:text-purple-400';
        case 'string':
            return 'text-emerald-600 dark:text-emerald-400';
        case 'function':
            return 'text-amber-600 dark:text-amber-400';
        case 'field':
            return 'text-cyan-600 dark:text-cyan-400';
        default:
            return 'text-[var(--text-primary)]';
    }
}

function quoteCqlValue(v: string): string {
    if (/^[A-Za-z0-9_.-]+$/.test(v)) return v;
    return `"${v.replace(/\\/g, '\\\\').replace(/"/g, '\\"')}"`;
}

export function CqlSearchBar({ value, onChange, onSubmit, metadata, serverError }: CqlSearchBarProps) {
    const { t } = useTranslation();
    const [mode, setMode] = useState<'basic' | 'cql'>(() => (value.trim() ? 'cql' : 'basic'));

    // Basic filter state (compiled to CQL on change)
    const [basicProject, setBasicProject] = useState('');
    const [basicType, setBasicType] = useState('');
    const [basicStatus, setBasicStatus] = useState('');
    const [basicPriority, setBasicPriority] = useState('');
    const [basicAssignee, setBasicAssignee] = useState('');
    const [basicText, setBasicText] = useState('');

    // CQL Autocomplete & Validation state
    const inputRef = useRef<HTMLInputElement | null>(null);
    const [suggestions, setSuggestions] = useState<CqlSuggestion[]>([]);
    const [showSuggestions, setShowSuggestions] = useState(false);
    const [activeIdx, setActiveIdx] = useState(0);
    const [validationMsg, setValidationMsg] = useState<string | null>(serverError ?? null);
    const [isValid, setIsValid] = useState<boolean>(!serverError);

    useEffect(() => {
        setValidationMsg(serverError ?? null);
        setIsValid(!serverError);
    }, [serverError]);

    useEffect(() => {
        if (mode !== 'cql') return;
        const timer = setTimeout(async () => {
            const cursor = inputRef.current?.selectionStart ?? value.length;
            try {
                const params = new URLSearchParams({
                    q: value,
                    cursor: String(cursor),
                    validate: '1',
                });
                const res = await fetch(`/cql/autocomplete?${params.toString()}`, {
                    headers: { Accept: 'application/json' },
                });
                if (!res.ok) return;
                const data = (await res.json()) as {
                    suggestions: CqlSuggestion[];
                    validation?: { valid: boolean; error: string | null };
                };
                setSuggestions(data.suggestions ?? []);
                setActiveIdx(0);
                if (data.validation) {
                    setIsValid(data.validation.valid);
                    setValidationMsg(data.validation.error ?? null);
                }
            } catch {
                // Ignore transient network errors while typing
            }
        }, 120);
        return () => clearTimeout(timer);
    }, [value, mode]);

    const highlightedTokens = useMemo(() => tokenizeCql(value), [value]);

    const buildBasicCql = (next: {
        project?: string;
        type?: string;
        status?: string;
        priority?: string;
        assignee?: string;
        text?: string;
    }) => {
        const p = next.project ?? basicProject;
        const it = next.type ?? basicType;
        const st = next.status ?? basicStatus;
        const pr = next.priority ?? basicPriority;
        const asg = next.assignee ?? basicAssignee;
        const txt = next.text ?? basicText;

        const parts: string[] = [];
        if (p) parts.push(`project = ${quoteCqlValue(p)}`);
        if (it) parts.push(`issuetype = ${quoteCqlValue(it)}`);
        if (st) parts.push(`status = ${quoteCqlValue(st)}`);
        if (pr) parts.push(`priority = ${quoteCqlValue(pr)}`);
        if (asg === '__unassigned__') {
            parts.push('assignee is EMPTY');
        } else if (asg === '__me__') {
            parts.push('assignee = currentUser()');
        } else if (asg) {
            parts.push(`assignee = ${quoteCqlValue(asg)}`);
        }
        if (txt.trim()) {
            parts.push(`text ~ ${quoteCqlValue(txt.trim())}`);
        }
        const compiled = parts.length > 0 ? `${parts.join(' AND ')} ORDER BY updated DESC` : '';
        onChange(compiled);
        return compiled;
    };

    const applySuggestion = (s: CqlSuggestion) => {
        const el = inputRef.current;
        const cursor = el?.selectionStart ?? value.length;
        const before = value.slice(0, cursor);
        const after = value.slice(cursor);
        // Replace trailing partial word before cursor if it shares prefix
        const wordMatch = before.match(/[A-Za-z0-9_.[\]"]+$/);
        const prefixStart = wordMatch ? cursor - wordMatch[0].length : cursor;
        const needsSpace =
            prefixStart > 0 && !/\s$/.test(value.slice(0, prefixStart)) && !s.insert_text.startsWith('(');
        const inserted =
            (needsSpace ? ' ' : '') + s.insert_text + (s.kind === 'operator' || s.kind === 'keyword' ? ' ' : '');
        const nextVal = value.slice(0, prefixStart) + inserted + after.replace(/^\s*/, '');
        onChange(nextVal);
        setShowSuggestions(false);
        requestAnimationFrame(() => {
            if (el) {
                const pos = prefixStart + inserted.length;
                el.focus();
                el.setSelectionRange(pos, pos);
            }
        });
    };

    const handleKeyDown = (e: KeyboardEvent<HTMLInputElement>) => {
        if (showSuggestions && suggestions.length > 0) {
            if (e.key === 'ArrowDown') {
                e.preventDefault();
                setActiveIdx((i) => (i + 1) % suggestions.length);
                return;
            }
            if (e.key === 'ArrowUp') {
                e.preventDefault();
                setActiveIdx((i) => (i - 1 + suggestions.length) % suggestions.length);
                return;
            }
            if (e.key === 'Tab' || (e.key === 'Enter' && e.shiftKey === false && suggestions[activeIdx])) {
                // If autocomplete dropdown is open and user presses Tab, complete it;
                // On Enter, if dropdown was explicitly navigated or prefix incomplete, complete only on Tab or click; Enter submits unless dropdown activeIdx was picked?
                // Let's let Tab complete and Enter submit when query looks complete, or complete if user explicitly arrowed!
                if (e.key === 'Tab') {
                    e.preventDefault();
                    applySuggestion(suggestions[activeIdx]);
                    return;
                }
            }
            if (e.key === 'Escape') {
                setShowSuggestions(false);
                return;
            }
        }
        if (e.key === 'Enter') {
            e.preventDefault();
            setShowSuggestions(false);
            onSubmit(value);
        }
    };

    const handleClear = () => {
        setBasicProject('');
        setBasicType('');
        setBasicStatus('');
        setBasicPriority('');
        setBasicAssignee('');
        setBasicText('');
        onChange('');
        onSubmit('');
    };

    return (
        <div className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3 shadow-xs">
            <div className="flex flex-wrap items-center gap-2">
                {/* Mode switcher */}
                <div className="inline-flex rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-subtle)] p-0.5">
                    <button
                        type="button"
                        onClick={() => setMode('basic')}
                        className={`inline-flex items-center gap-1.5 rounded-md px-2.5 py-1 text-xs font-medium transition-colors ${
                            mode === 'basic'
                                ? 'bg-[var(--bg-surface)] text-[var(--text-primary)] shadow-xs'
                                : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                        }`}
                    >
                        <ListFilter className="h-3.5 w-3.5" />
                        {t('search.navigator.modeBasic')}
                    </button>
                    <button
                        type="button"
                        onClick={() => setMode('cql')}
                        className={`inline-flex items-center gap-1.5 rounded-md px-2.5 py-1 text-xs font-medium transition-colors ${
                            mode === 'cql'
                                ? 'bg-[var(--bg-surface)] text-[var(--text-primary)] shadow-xs'
                                : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                        }`}
                    >
                        <Code2 className="h-3.5 w-3.5" />
                        {t('search.navigator.modeCql')}
                    </button>
                </div>

                {mode === 'basic' ? (
                    <div className="flex flex-1 flex-wrap items-center gap-2">
                        <Input
                            value={basicText}
                            onChange={(e) => {
                                const txt = e.target.value;
                                setBasicText(txt);
                                buildBasicCql({ text: txt });
                            }}
                            onKeyDown={(e) => {
                                if (e.key === 'Enter') {
                                    onSubmit(buildBasicCql({}));
                                }
                            }}
                            placeholder={t('search.navigator.searchText')}
                            className="h-8 w-48 text-xs"
                        />

                        <Select
                            value={basicProject || '__all__'}
                            onValueChange={(raw) => {
                                const v = raw === '__all__' ? '' : raw;
                                setBasicProject(v);
                                const j = buildBasicCql({ project: v });
                                onSubmit(j);
                            }}
                        >
                            <SelectTrigger className="h-8 w-auto min-w-[140px] text-xs">
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                <SelectItem value="__all__">{t('search.navigator.allProjects')}</SelectItem>
                                {metadata.projects.map((p) => (
                                    <SelectItem key={p.id} value={p.key}>
                                        {p.key} — {p.name}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>

                        <Select
                            value={basicType || '__all__'}
                            onValueChange={(raw) => {
                                const v = raw === '__all__' ? '' : raw;
                                setBasicType(v);
                                const j = buildBasicCql({ type: v });
                                onSubmit(j);
                            }}
                        >
                            <SelectTrigger className="h-8 w-auto min-w-[120px] text-xs">
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                <SelectItem value="__all__">{t('search.navigator.allTypes')}</SelectItem>
                                {metadata.issueTypes.map((it) => (
                                    <SelectItem key={it.id} value={it.name}>
                                        {it.name}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>

                        <Select
                            value={basicStatus || '__all__'}
                            onValueChange={(raw) => {
                                const v = raw === '__all__' ? '' : raw;
                                setBasicStatus(v);
                                const j = buildBasicCql({ status: v });
                                onSubmit(j);
                            }}
                        >
                            <SelectTrigger className="h-8 w-auto min-w-[120px] text-xs">
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                <SelectItem value="__all__">{t('search.navigator.allStatuses')}</SelectItem>
                                {metadata.statuses.map((st) => (
                                    <SelectItem key={st.id} value={st.name}>
                                        {st.name}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>

                        <Select
                            value={basicPriority || '__all__'}
                            onValueChange={(raw) => {
                                const v = raw === '__all__' ? '' : raw;
                                setBasicPriority(v);
                                const j = buildBasicCql({ priority: v });
                                onSubmit(j);
                            }}
                        >
                            <SelectTrigger className="h-8 w-auto min-w-[120px] text-xs">
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                <SelectItem value="__all__">{t('search.navigator.allPriorities')}</SelectItem>
                                {metadata.priorities.map((pr) => (
                                    <SelectItem key={pr.id} value={pr.name}>
                                        {pr.name}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>

                        <Select
                            value={basicAssignee || '__all__'}
                            onValueChange={(raw) => {
                                const v = raw === '__all__' ? '' : raw;
                                setBasicAssignee(v);
                                const j = buildBasicCql({ assignee: v });
                                onSubmit(j);
                            }}
                        >
                            <SelectTrigger className="h-8 w-auto min-w-[140px] text-xs">
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                <SelectItem value="__all__">{t('search.navigator.allAssignees')}</SelectItem>
                                <SelectItem value="__me__">currentUser()</SelectItem>
                                <SelectItem value="__unassigned__">{t('search.bulk.unassigned')}</SelectItem>
                                {metadata.users.map((u) => (
                                    <SelectItem key={u.id} value={u.email}>
                                        {u.name}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>
                    </div>
                ) : (
                    <div className="relative flex-1">
                        <div className="relative flex items-center rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)] px-3 py-1.5 font-mono text-xs focus-within:border-[var(--accent-fg)]">
                            {/* Syntax highlight overlay */}
                            <div
                                aria-hidden
                                className="pointer-events-none absolute inset-0 overflow-hidden whitespace-pre px-3 py-1.5 font-mono text-xs leading-5"
                            >
                                {highlightedTokens.length > 0 ? (
                                    highlightedTokens.map((tok, idx) => (
                                        <span key={idx} className={tokenClassName(tok.kind)}>
                                            {tok.text}
                                        </span>
                                    ))
                                ) : (
                                    <span className="text-[var(--text-muted)]">
                                        {t('search.navigator.cqlPlaceholder')}
                                    </span>
                                )}
                            </div>
                            <input
                                ref={inputRef}
                                type="text"
                                value={value}
                                onFocus={() => setShowSuggestions(true)}
                                onBlur={() => setTimeout(() => setShowSuggestions(false), 160)}
                                onChange={(e) => {
                                    onChange(e.target.value);
                                    setShowSuggestions(true);
                                }}
                                onKeyDown={handleKeyDown}
                                spellCheck={false}
                                autoComplete="off"
                                className="relative z-10 w-full bg-transparent font-mono text-xs leading-5 text-transparent caret-[var(--text-primary)] outline-none"
                                aria-label={t('ui.cqlQuery')}
                            />
                            <div className="relative z-10 ml-2 flex shrink-0 items-center gap-1">
                                {value.trim() &&
                                    (isValid ? (
                                        <span
                                            title={t('search.navigator.validCql')}
                                            className="inline-flex items-center text-emerald-500"
                                        >
                                            <CheckCircle2 className="h-3.5 w-3.5" />
                                        </span>
                                    ) : (
                                        <span
                                            title={validationMsg ?? t('search.navigator.invalidCql')}
                                            className="inline-flex items-center text-rose-500"
                                        >
                                            <AlertCircle className="h-3.5 w-3.5" />
                                        </span>
                                    ))}
                            </div>
                        </div>

                        {showSuggestions && suggestions.length > 0 && (
                            <div className="absolute left-0 right-0 top-full z-50 mt-1 max-h-60 overflow-y-auto rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-1 shadow-lg">
                                {suggestions.slice(0, 14).map((s, idx) => (
                                    <button
                                        key={`${s.kind}-${s.label}-${idx}`}
                                        type="button"
                                        onMouseDown={(e) => {
                                            e.preventDefault();
                                            applySuggestion(s);
                                        }}
                                        className={`flex w-full items-center justify-between rounded-md px-2.5 py-1.5 text-left text-xs ${
                                            idx === activeIdx
                                                ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                                : 'text-[var(--text-primary)] hover:bg-[var(--bg-hover)]'
                                        }`}
                                    >
                                        <span className="font-mono font-medium">{s.label}</span>
                                        <span className="ml-2 flex items-center gap-2 text-[11px] text-[var(--text-muted)]">
                                            {s.detail && <span>{s.detail}</span>}
                                            <span className="rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 uppercase">
                                                {s.kind}
                                            </span>
                                        </span>
                                    </button>
                                ))}
                            </div>
                        )}
                    </div>
                )}

                <div className="flex items-center gap-1.5">
                    <Button size="sm" onClick={() => onSubmit(value)} className="h-8 gap-1.5 text-xs">
                        <Search className="h-3.5 w-3.5" />
                        {t('search.navigator.searchBtn')}
                    </Button>
                    {value && (
                        <Button size="sm" variant="ghost" onClick={handleClear} className="h-8 gap-1 text-xs">
                            <X className="h-3.5 w-3.5" />
                            {t('search.navigator.clearBtn')}
                        </Button>
                    )}
                </div>
            </div>

            {mode === 'cql' && !isValid && validationMsg && (
                <p className="mt-1.5 flex items-center gap-1.5 text-xs text-rose-500">
                    <AlertCircle className="h-3.5 w-3.5 shrink-0" />
                    <span>{validationMsg}</span>
                </p>
            )}
        </div>
    );
}
