import type { Node as PmNode, Slice } from '@tiptap/pm/model';
import { drawioBlockFromFence } from '@/lib/drawio';
import type { StatusBadgeColor, TipTapDoc } from '@/types/docs';

export interface TipTapMark {
    type: string;
    attrs?: Record<string, unknown>;
}

export interface TipTapNode {
    type: string;
    attrs?: Record<string, unknown>;
    text?: string;
    marks?: TipTapMark[];
    content?: TipTapNode[];
}

const VALID_STATUS_COLORS = new Set<StatusBadgeColor>(['neutral', 'blue', 'green', 'yellow', 'red', 'purple']);
const MAX_NESTING_DEPTH = 64;
const INLINE_NODE_TYPES = new Set([
    'text',
    'hardBreak',
    'issueEmbed',
    'pageEmbed',
    'mention',
    'statusBadge',
    'dateInline',
    'anchor',
    'mathInline',
    'footnoteReference',
]);

export function isSafeCssColor(raw: string): boolean {
    const s = raw.trim();
    if (/^#[0-9a-fA-F]{3,8}$/.test(s)) return true;
    if (/^var\(--[A-Za-z0-9_-]{1,64}\)$/.test(s)) return true;
    return false;
}

export function isValidIsoDate(raw: string): boolean {
    const m = raw.trim().match(/^(\d{4})-(\d{2})-(\d{2})$/);
    if (!m) return false;
    const year = Number(m[1]);
    const month = Number(m[2]);
    const day = Number(m[3]);
    if (month < 1 || month > 12 || day < 1) return false;
    const isLeap = (year % 4 === 0 && year % 100 !== 0) || year % 400 === 0;
    const maxDays = [31, isLeap ? 29 : 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    return day <= maxDays[month - 1];
}

export function isSafeAnchorId(raw: string): boolean {
    return /^[A-Za-z0-9_-]{1,64}$/.test(raw.trim());
}

function sanitizeCodeLanguage(raw: string): string | null {
    const trimmed = raw.trim();
    if (!trimmed || trimmed.length > 32) return null;
    return /^[A-Za-z0-9_.+-]+$/.test(trimmed) ? trimmed : null;
}

function sanitizeStringList(raw: unknown, maxItems: number, maxLen: number): string[] {
    if (!Array.isArray(raw)) return [];
    const out: string[] = [];
    const seen = new Set<string>();
    for (const item of raw) {
        if (typeof item === 'string') {
            const clean = item.trim().slice(0, maxLen);
            if (clean && !seen.has(clean)) {
                seen.add(clean);
                out.push(clean);
                if (out.length >= maxItems) break;
            }
        }
    }
    return out;
}

const CALLOUT_DEFAULT_ICONS: Record<string, string> = {
    info: '💡',
    warning: '⚠️',
    success: '✅',
    danger: '🚨',
    neutral: '📝',
};

const TONE_TO_DIRECTIVE: Record<string, string> = {
    info: 'NOTE',
    warning: 'WARNING',
    success: 'TIP',
    danger: 'CAUTION',
    neutral: 'NEUTRAL',
};

function directiveToTone(dir: string): 'info' | 'warning' | 'success' | 'danger' | 'neutral' {
    switch (dir.toUpperCase()) {
        case 'WARNING':
            return 'warning';
        case 'TIP':
        case 'SUCCESS':
            return 'success';
        case 'CAUTION':
        case 'DANGER':
            return 'danger';
        case 'NEUTRAL':
            return 'neutral';
        default:
            return 'info';
    }
}

export function isSafeUrl(raw: string): boolean {
    const url = raw.trim();
    if (!url) return false;
    for (let i = 0; i < url.length; i++) {
        const code = url.charCodeAt(i);
        if (code < 0x20 || code === 0x7f) return false;
    }
    const lower = url.toLowerCase();
    return (
        lower.startsWith('http://') ||
        lower.startsWith('https://') ||
        (url.startsWith('/') && !url.startsWith('//')) ||
        url.startsWith('#')
    );
}

export function looksLikeMarkdown(text: string): boolean {
    const trimmed = text.trim();
    if (!trimmed || /^https?:\/\/\S+$/i.test(trimmed)) return false;

    const lines = trimmed.split(/\r?\n/);
    let score = 0;
    for (const line of lines) {
        if (/^#{1,6}\s+\S/.test(line)) score += 2;
        else if (/^(`{3,}|~{3,})\s*\S*/.test(line)) score += 3;
        else if (/^>\s+\[!(NOTE|INFO|TIP|WARNING|CAUTION|DANGER|SUCCESS|NEUTRAL)\]/i.test(line)) score += 3;
        else if (/^>\s+\S/.test(line)) score += 1;
        else if (/^\s*[-*+]\s+\[[ xX]\]\s+/.test(line)) score += 2;
        else if (/^\s*([-*+]|\d+\.)\s+\S/.test(line)) score += 1;
        else if (/^\|.+\|\s*$/.test(line)) score += 2;
        else if (/^\s*([-*_])\1{2,}\s*$/.test(line) && lines.length > 1) score += 1;
        else if (
            /^<(details)(\s+open)?>/i.test(line) ||
            /^\[\[(toc|page:\d+|issue:[A-Z]|excerpt-include:\d+)/.test(line)
        )
            score += 2;
        else if (/^:::(columns|tabs|excerpt|toggle)/i.test(line)) score += 2;
        else if (/^\$\$\s*$/.test(line)) score += 2;
    }
    if (score >= 2) return true;
    if (/\*\*[^*\n]+\*\*|~~[^~\n]+~~|`[^`\n]+`|\[[^\]\n]+\]\(https?:\/\/[^)\s]+\)/.test(trimmed)) return true;
    if (/^\s*[-*+]\s+\S/.test(trimmed) && lines.length >= 2) return true;
    return false;
}

function stripFrontmatter(md: string): string {
    const match = md.match(/^---\r?\n[\s\S]*?\r?\n---(?:\r?\n|$)/);
    return match ? md.slice(match[0].length) : md;
}

const PRESERVED_NODE_TYPES = new Set([
    ...INLINE_NODE_TYPES,
    'paragraph',
    'heading',
    'horizontalRule',
    'codeBlock',
    'mermaidBlock',
    'drawioBlock',
    'layoutColumns',
    'layoutColumn',
    'tabsBlock',
    'tabPanel',
    'excerpt',
    'excerptInclude',
    'contentByLabel',
    'pagePropertiesReport',
    'inlineTasksReport',
    'inlineDatabase',
    'cqlIssuesBlock',
    'openApiBlock',
    'syncedBlock',
    'blockquote',
    'callout',
    'toggleBlock',
    'tocBlock',
    'image',
    'mediaEmbed',
    'smartLink',
    'mathBlock',
    'footnoteDefinition',
    'bulletList',
    'orderedList',
    'taskList',
    'listItem',
    'taskItem',
    'table',
    'tableRow',
    'tableHeader',
    'tableCell',
]);
const PRESERVED_MARK_TYPES = new Set([
    'code',
    'bold',
    'italic',
    'strike',
    'underline',
    'subscript',
    'superscript',
    'highlight',
    'textStyle',
    'link',
    'commentHighlight',
    'suggestionInsert',
    'suggestionDelete',
]);
const URL_ATTRS = ['href', 'src', 'url', 'spec_url', 'icon_url', 'image_url'];
const DIRECTIVE_BLOCK_TYPES = new Set(['inlineDatabase', 'cqlIssuesBlock', 'openApiBlock', 'table']);

function hasSafeUrls(attrs: unknown): boolean {
    if (attrs === undefined || attrs === null) return true;
    if (typeof attrs !== 'object' || Array.isArray(attrs)) return false;
    const record = attrs as Record<string, unknown>;
    return URL_ATTRS.every((key) => !record[key] || (typeof record[key] === 'string' && isSafeUrl(record[key])));
}

/** Rejects node types the editor cannot load, because one unknown type would blank the whole page. */
function isPreservableNode(raw: unknown, depth = 0): raw is TipTapNode {
    if (!raw || typeof raw !== 'object' || depth >= MAX_NESTING_DEPTH) return false;
    const node = raw as TipTapNode;
    if (!PRESERVED_NODE_TYPES.has(node.type) || !hasSafeUrls(node.attrs)) return false;
    if (node.type === 'text' && (typeof node.text !== 'string' || !node.text)) return false;
    if (node.marks !== undefined) {
        if (!Array.isArray(node.marks)) return false;
        if (!node.marks.every((m) => m && PRESERVED_MARK_TYPES.has(m.type) && hasSafeUrls(m.attrs))) return false;
    }
    if (node.content === undefined) return true;
    return Array.isArray(node.content) && node.content.every((child) => isPreservableNode(child, depth + 1));
}

/** One-line JSON directive for blocks that Markdown has no syntax for. */
function serializeBlockDirective(node: TipTapNode): string {
    const json = JSON.stringify({ type: node.type, attrs: node.attrs, content: node.content });
    return `<!-- block:${json.replace(/</g, '\\u003c').replace(/>/g, '\\u003e')} -->`;
}

function parseBlockDirective(line: string): TipTapNode | null {
    if (!line.startsWith('<!-- block:') || !line.endsWith('-->')) return null;
    try {
        const raw = JSON.parse(line.slice(11, -3).trim()) as unknown;
        return isPreservableNode(raw) && DIRECTIVE_BLOCK_TYPES.has(raw.type) ? raw : null;
    } catch {
        return null;
    }
}

function parseSyncedBlockAttrs(line: string): Record<string, unknown> | null {
    if (!line.startsWith(':::synced{')) return null;
    try {
        const raw = JSON.parse(line.slice(9)) as Record<string, unknown>;
        if (typeof raw.sync_group_id !== 'string') return null;
        if (raw.sync_group_id && !isSafeAnchorId(raw.sync_group_id)) return null;
        return {
            sync_group_id: raw.sync_group_id,
            source_page_id: typeof raw.source_page_id === 'number' ? raw.source_page_id : null,
            restricted: raw.restricted === true,
            can_edit: raw.can_edit !== false,
        };
    } catch {
        return null;
    }
}

/** Marks that attach comments and suggestions to text, with the tag that carries them in Markdown source. */
const ANNOTATION_TAGS: Record<string, { tag: string; attrs: Record<string, string> }> = {
    commentHighlight: { tag: 'comment', attrs: { anchorId: 'id' } },
    suggestionInsert: {
        tag: 'ins',
        attrs: {
            suggestion_id: 'data-suggestion-id',
            author_id: 'data-author-id',
            author_name: 'data-author-name',
            created_at: 'data-created-at',
        },
    },
    suggestionDelete: {
        tag: 'del',
        attrs: {
            suggestion_id: 'data-suggestion-id',
            author_id: 'data-author-id',
            author_name: 'data-author-name',
            created_at: 'data-created-at',
        },
    },
};

function escapeTagAttr(value: string): string {
    return value
        .replace(/&/g, '&amp;')
        .replace(/"/g, '&quot;')
        .replace(/</g, '&lt;')
        .replace(/>/g, '&gt;')
        .replace(/\s+/g, ' ');
}

function unescapeTagAttr(value: string): string {
    return value
        .replace(/&lt;/g, '<')
        .replace(/&gt;/g, '>')
        .replace(/&quot;/g, '"')
        .replace(/&amp;/g, '&');
}

function wrapAnnotations(out: string, marks: TipTapMark[] | undefined): string {
    let wrapped = out;
    for (const mark of marks ?? []) {
        const spec = ANNOTATION_TAGS[mark.type];
        if (!spec) continue;
        const attrs = Object.entries(spec.attrs)
            .map(([key, name]) => [name, strAttr(mark.attrs, key)])
            .filter(([, value]) => value)
            .map(([name, value]) => ` ${name}="${escapeTagAttr(value)}"`)
            .join('');
        if (attrs) wrapped = `<${spec.tag}${attrs}>${wrapped}</${spec.tag}>`;
    }
    return wrapped;
}

function parseAnnotation(text: string, start: number): { mark: TipTapMark; inner: string; end: number } | null {
    for (const [type, spec] of Object.entries(ANNOTATION_TAGS)) {
        if (!text.startsWith(`<${spec.tag} `, start)) continue;
        const openEnd = text.indexOf('>', start);
        if (openEnd === -1) return null;
        const openTag = text.slice(start, openEnd);
        const attrs: Record<string, unknown> = {};
        for (const [key, name] of Object.entries(spec.attrs)) {
            const value = openTag.match(new RegExp(` ${name}="([^"]*)"`))?.[1];
            if (value === undefined) continue;
            attrs[key] = key === 'author_id' ? Number(value) || 0 : unescapeTagAttr(value);
        }
        if (!attrs.anchorId && !attrs.suggestion_id) return null;

        const tagRe = new RegExp(`<${spec.tag} |</${spec.tag}>`, 'g');
        tagRe.lastIndex = openEnd + 1;
        let depth = 1;
        for (let m = tagRe.exec(text); m; m = tagRe.exec(text)) {
            depth += m[0].startsWith('</') ? -1 : 1;
            if (depth === 0) {
                return { mark: { type, attrs }, inner: text.slice(openEnd + 1, m.index), end: tagRe.lastIndex };
            }
        }
        return null;
    }
    return null;
}

function splitTableRow(line: string): string[] {
    let inner = line.trim();
    if (inner.startsWith('|')) inner = inner.slice(1);
    if (inner.endsWith('|')) inner = inner.slice(0, -1);
    const cells: string[] = [];
    let cur = '';
    for (let i = 0; i < inner.length; i++) {
        if (inner[i] === '\\' && i + 1 < inner.length && inner[i + 1] === '|') {
            cur += '|';
            i++;
        } else if (inner[i] === '|') {
            cells.push(cur.trim());
            cur = '';
        } else {
            cur += inner[i];
        }
    }
    cells.push(cur.trim());
    return cells;
}

function isTableSeparator(line: string): boolean {
    const trimmed = line.trim();
    if (!trimmed.includes('|') || !trimmed.includes('-')) return false;
    const cells = splitTableRow(trimmed);
    return cells.length > 0 && cells.every((c) => /^:?-{3,}:?$/.test(c));
}

function parseInline(text: string, depth = 0): TipTapNode[] {
    if (!text) return [];
    if (depth >= MAX_NESTING_DEPTH) return [{ type: 'text', text }];
    const nodes: TipTapNode[] = [];
    let i = 0;

    const pushText = (str: string, marks?: TipTapMark[]) => {
        if (!str) return;
        const last = nodes[nodes.length - 1];
        const markKey = marks && marks.length > 0 ? JSON.stringify(marks) : '';
        const lastKey = last?.marks && last.marks.length > 0 ? JSON.stringify(last.marks) : '';
        if (last && last.type === 'text' && markKey === lastKey) {
            last.text = (last.text ?? '') + str;
        } else {
            nodes.push(marks && marks.length > 0 ? { type: 'text', text: str, marks } : { type: 'text', text: str });
        }
    };

    while (i < text.length) {
        // Escaped char
        if (text[i] === '\\' && i + 1 < text.length) {
            pushText(text[i + 1]);
            i += 2;
            continue;
        }

        // Date inline HTML comment <!-- date:YYYY-MM-DD -->
        if (text.startsWith('<!-- date:', i)) {
            const end = text.indexOf('-->', i);
            if (end !== -1) {
                const dateStr = text.slice(i + 10, end).trim();
                if (isValidIsoDate(dateStr)) {
                    nodes.push({ type: 'dateInline', attrs: { date: dateStr } });
                    i = end + 3;
                    continue;
                }
            }
        }

        // Anchor HTML comment <!-- anchor:id -->
        if (text.startsWith('<!-- anchor:', i)) {
            const end = text.indexOf('-->', i);
            if (end !== -1) {
                const id = text.slice(i + 12, end).trim();
                if (isSafeAnchorId(id)) {
                    nodes.push({ type: 'anchor', attrs: { id } });
                    i = end + 3;
                    continue;
                }
            }
        }

        // Status badge HTML comment <!-- status:color|label -->
        if (text.startsWith('<!-- status:', i)) {
            const end = text.indexOf('-->', i);
            if (end !== -1) {
                const payload = text.slice(i + 12, end).trim();
                const sep = payload.indexOf('|');
                if (sep !== -1) {
                    const colorRaw = payload.slice(0, sep).trim() as StatusBadgeColor;
                    const label = payload.slice(sep + 1).trim();
                    if (label) {
                        nodes.push({
                            type: 'statusBadge',
                            attrs: {
                                label: label.slice(0, 64),
                                color: VALID_STATUS_COLORS.has(colorRaw) ? colorRaw : 'neutral',
                            },
                        });
                        i = end + 3;
                        continue;
                    }
                }
            }
        }

        // [status:color|label]
        if (text.startsWith('[status:', i)) {
            const close = text.indexOf(']', i);
            if (close !== -1) {
                const payload = text.slice(i + 8, close);
                const sep = payload.indexOf('|');
                if (sep !== -1) {
                    const colorRaw = payload.slice(0, sep).trim() as StatusBadgeColor;
                    const label = payload.slice(sep + 1).trim();
                    if (label) {
                        nodes.push({
                            type: 'statusBadge',
                            attrs: {
                                label: label.slice(0, 64),
                                color: VALID_STATUS_COLORS.has(colorRaw) ? colorRaw : 'neutral',
                            },
                        });
                        i = close + 1;
                        continue;
                    }
                }
            }
        }

        // [[issue:KEY-12]] or [[issue:KEY-12|Summary]]
        if (text.startsWith('[[issue:', i)) {
            const close = text.indexOf(']]', i);
            if (close !== -1) {
                const body = text.slice(i + 8, close);
                const key = body.split('|')[0].trim().toUpperCase();
                if (/^[A-Z][A-Z0-9]{1,9}-\d+$/.test(key)) {
                    nodes.push({ type: 'issueEmbed', attrs: { issue_id: null, issue_key: key } });
                    i = close + 2;
                    continue;
                }
            }
        }

        // [[page:123|Title]]
        if (text.startsWith('[[page:', i)) {
            const m = text.slice(i).match(/^\[\[page:(\d+)\|([^\]]*)\]\]/);
            if (m) {
                nodes.push({
                    type: 'pageEmbed',
                    attrs: { page_id: Number(m[1]), title: m[2].trim() },
                });
                i += m[0].length;
                continue;
            }
        }

        // [[excerpt-include:123|Name]] or [[excerpt-include:123]]
        if (text.startsWith('[[excerpt-include:', i)) {
            const close = text.indexOf(']]', i);
            if (close !== -1) {
                const spec = text.slice(i + 18, close);
                const pipeIdx = spec.indexOf('|');
                const idPart = (pipeIdx === -1 ? spec : spec.slice(0, pipeIdx)).trim();
                const namePart = pipeIdx === -1 ? '' : spec.slice(pipeIdx + 1).trim();
                if (/^\d+$/.test(idPart)) {
                    nodes.push({
                        type: 'excerptInclude',
                        attrs: {
                            page_id: Number(idPart),
                            ...(namePart ? { excerpt_name: namePart.slice(0, 80) } : {}),
                            show_panel: true,
                        },
                    });
                    i = close + 2;
                    continue;
                }
            }
        }

        // [[mention:type|id|label|handle]]
        if (text.startsWith('[[mention:', i)) {
            const close = text.indexOf(']]', i);
            if (close !== -1) {
                const parts = text.slice(i + 10, close).split('|');
                if (parts.length >= 3) {
                    const [type, id, label, handle] = parts;
                    nodes.push({
                        type: 'mention',
                        attrs: {
                            id,
                            label,
                            type: type === 'team' ? 'team' : 'user',
                            ...(handle ? { handle } : {}),
                        },
                    });
                    i = close + 2;
                    continue;
                }
            }
        }

        // Footnote reference [^id]
        if (text.startsWith('[^', i)) {
            const m = text.slice(i).match(/^\[\^([A-Za-z0-9_-]{1,64})\]/);
            if (m) {
                nodes.push({ type: 'footnoteReference', attrs: { id: m[1] } });
                i += m[0].length;
                continue;
            }
        }

        // Inline math $...$
        if (text[i] === '$' && text[i + 1] !== '$' && text[i + 1] !== ' ') {
            const close = text.indexOf('$', i + 1);
            if (close > i + 1 && !text.slice(i + 1, close).includes('\n') && text[close - 1] !== ' ') {
                nodes.push({ type: 'mathInline', attrs: { latex: text.slice(i + 1, close) } });
                i = close + 1;
                continue;
            }
        }

        // Inline code `...`
        if (text[i] === '`') {
            const close = text.indexOf('`', i + 1);
            if (close > i + 1) {
                pushText(text.slice(i + 1, close), [{ type: 'code' }]);
                i = close + 1;
                continue;
            }
        }

        // Bold **...** or __...__
        if (text.startsWith('**', i) || text.startsWith('__', i)) {
            const delim = text.slice(i, i + 2);
            const close = text.indexOf(delim, i + 2);
            if (close > i + 2) {
                const inner = parseInline(text.slice(i + 2, close), depth + 1);
                for (const n of inner) {
                    if (n.type === 'text') {
                        pushText(n.text ?? '', [...(n.marks ?? []), { type: 'bold' }]);
                    } else {
                        nodes.push(n);
                    }
                }
                i = close + 2;
                continue;
            }
        }

        // Strikethrough ~~...~~
        if (text.startsWith('~~', i)) {
            const close = text.indexOf('~~', i + 2);
            if (close > i + 2) {
                const inner = parseInline(text.slice(i + 2, close), depth + 1);
                for (const n of inner) {
                    if (n.type === 'text') {
                        pushText(n.text ?? '', [...(n.marks ?? []), { type: 'strike' }]);
                    } else {
                        nodes.push(n);
                    }
                }
                i = close + 2;
                continue;
            }
        }

        // Italic *...* or _..._
        if ((text[i] === '*' || text[i] === '_') && text[i + 1] !== text[i] && text[i + 1] !== ' ') {
            const delim = text[i];
            const close = text.indexOf(delim, i + 1);
            if (close > i + 1 && text[close - 1] !== ' ') {
                const inner = parseInline(text.slice(i + 1, close), depth + 1);
                for (const n of inner) {
                    if (n.type === 'text') {
                        pushText(n.text ?? '', [...(n.marks ?? []), { type: 'italic' }]);
                    } else {
                        nodes.push(n);
                    }
                }
                i = close + 1;
                continue;
            }
        }

        // Line break <br>
        const lineBreak = text[i] === '<' ? /^<br\s*\/?>/i.exec(text.slice(i, i + 8)) : null;
        if (lineBreak) {
            nodes.push({ type: 'hardBreak' });
            i += lineBreak[0].length;
            continue;
        }

        // Comment and suggestion anchors
        const annotation = text[i] === '<' ? parseAnnotation(text, i) : null;
        if (annotation) {
            for (const n of parseInline(annotation.inner, depth + 1)) {
                const marks = [...(n.marks ?? []), annotation.mark];
                if (n.type === 'text') pushText(n.text ?? '', marks);
                else nodes.push({ ...n, marks });
            }
            i = annotation.end;
            continue;
        }

        // Underline <u>...</u>
        if (text.startsWith('<u>', i)) {
            const close = text.indexOf('</u>', i + 3);
            if (close !== -1) {
                const inner = parseInline(text.slice(i + 3, close), depth + 1);
                for (const n of inner) {
                    if (n.type === 'text') {
                        pushText(n.text ?? '', [...(n.marks ?? []), { type: 'underline' }]);
                    } else {
                        nodes.push(n);
                    }
                }
                i = close + 4;
                continue;
            }
        }

        // Subscript <sub>...</sub> and Superscript <sup>...</sup>
        if (text.startsWith('<sub>', i) || text.startsWith('<sup>', i)) {
            const isSub = text.startsWith('<sub>', i);
            const closeTag = isSub ? '</sub>' : '</sup>';
            const close = text.indexOf(closeTag, i + 5);
            if (close !== -1) {
                const inner = parseInline(text.slice(i + 5, close), depth + 1);
                const mark: TipTapMark = { type: isSub ? 'subscript' : 'superscript' };
                for (const n of inner) {
                    if (n.type === 'text') {
                        pushText(n.text ?? '', [...(n.marks ?? []), mark]);
                    } else {
                        nodes.push(n);
                    }
                }
                i = close + 6;
                continue;
            }
        }

        // Highlight <mark ...>...</mark>
        if (text.startsWith('<mark>', i) || text.startsWith('<mark ', i)) {
            const openEnd = text.indexOf('>', i);
            if (openEnd !== -1) {
                const close = text.indexOf('</mark>', openEnd + 1);
                if (close !== -1) {
                    const openTag = text.slice(i, openEnd + 1);
                    const colorMatch = openTag.match(/data-color="([^"]+)"/);
                    const color = colorMatch && isSafeCssColor(colorMatch[1]) ? colorMatch[1].trim() : undefined;
                    const mark: TipTapMark = color ? { type: 'highlight', attrs: { color } } : { type: 'highlight' };
                    const inner = parseInline(text.slice(openEnd + 1, close), depth + 1);
                    for (const n of inner) {
                        if (n.type === 'text') {
                            pushText(n.text ?? '', [...(n.marks ?? []), mark]);
                        } else {
                            nodes.push(n);
                        }
                    }
                    i = close + 7;
                    continue;
                }
            }
        }

        // TextStyle <span style="color:...">...</span>
        if (text.startsWith('<span ', i)) {
            const openEnd = text.indexOf('>', i);
            if (openEnd !== -1) {
                const close = text.indexOf('</span>', openEnd + 1);
                if (close !== -1) {
                    const openTag = text.slice(i, openEnd + 1);
                    const styleMatch = openTag.match(/style="([^"]+)"/);
                    const colorDecl = styleMatch?.[1]
                        .split(';')
                        .map((d) => d.trim())
                        .find((d) => /^color\s*:/i.test(d));
                    const rawColor = colorDecl ? colorDecl.split(':').slice(1).join(':').trim() : '';
                    const inner = parseInline(text.slice(openEnd + 1, close), depth + 1);
                    if (rawColor && isSafeCssColor(rawColor)) {
                        const mark: TipTapMark = { type: 'textStyle', attrs: { color: rawColor } };
                        for (const n of inner) {
                            if (n.type === 'text') {
                                pushText(n.text ?? '', [...(n.marks ?? []), mark]);
                            } else {
                                nodes.push(n);
                            }
                        }
                    } else {
                        for (const n of inner) nodes.push(n);
                    }
                    i = close + 7;
                    continue;
                }
            }
        }

        // Link [label](url)
        if (text[i] === '[') {
            const m = text.slice(i).match(/^\[([^\]]+)\]\(([^)\s]+)(?:\s+"([^"]*)")?\)/);
            if (m) {
                const [, label, href, title] = m;
                const inner = parseInline(label, depth + 1);
                if (isSafeUrl(href)) {
                    const linkMark: TipTapMark = { type: 'link', attrs: { href, ...(title ? { title } : {}) } };
                    for (const n of inner) {
                        if (n.type === 'text') {
                            pushText(n.text ?? '', [...(n.marks ?? []), linkMark]);
                        } else {
                            nodes.push(n);
                        }
                    }
                } else {
                    for (const n of inner) nodes.push(n);
                }
                i += m[0].length;
                continue;
            }
        }

        // Standalone #KEY-12 issue reference
        if (text[i] === '#' && (i === 0 || /[\s(]/.test(text[i - 1]))) {
            const m = text.slice(i).match(/^#([A-Z][A-Z0-9]{1,9}-\d+)\b/);
            if (m) {
                nodes.push({ type: 'issueEmbed', attrs: { issue_id: null, issue_key: m[1] } });
                i += m[0].length;
                continue;
            }
        }

        pushText(text[i]);
        i++;
    }

    return nodes;
}

function splitInlineBlockMacros(inlineNodes: TipTapNode[]): TipTapNode[] {
    const blocks: TipTapNode[] = [];
    let currentInline: TipTapNode[] = [];
    const flushInline = () => {
        if (currentInline.length === 0) return;
        const hasMeaningful = currentInline.some((n) => n.type !== 'text' || (n.text ?? '').trim().length > 0);
        if (hasMeaningful) {
            blocks.push({ type: 'paragraph', content: currentInline });
        }
        currentInline = [];
    };
    for (const node of inlineNodes) {
        if (node.type === 'excerptInclude' || node.type === 'mathBlock') {
            flushInline();
            blocks.push(node);
        } else {
            currentInline.push(node);
        }
    }
    flushInline();
    return blocks.length > 0 ? blocks : [{ type: 'paragraph' }];
}

function paragraphNodes(text: string): TipTapNode[] {
    return splitInlineBlockMacros(parseInline(text));
}

type ListKind = 'bullet' | 'ordered' | 'task';

interface ListLineInfo {
    indent: number;
    kind: ListKind;
    checked?: boolean;
    start?: number;
    text: string;
}

function matchListLine(line: string): ListLineInfo | null {
    const taskMatch = line.match(/^(\s*)[-*+]\s+\[([ xX])\]\s*(.*)$/);
    if (taskMatch) {
        return {
            indent: taskMatch[1].replace(/\t/g, '  ').length,
            kind: 'task',
            checked: taskMatch[2].toLowerCase() === 'x',
            text: taskMatch[3],
        };
    }
    const bulletMatch = line.match(/^(\s*)[-*+]\s+(.*)$/);
    if (bulletMatch) {
        return {
            indent: bulletMatch[1].replace(/\t/g, '  ').length,
            kind: 'bullet',
            text: bulletMatch[2],
        };
    }
    const ordMatch = line.match(/^(\s*)(\d+)\.\s+(.*)$/);
    if (ordMatch) {
        return {
            indent: ordMatch[1].replace(/\t/g, '  ').length,
            kind: 'ordered',
            start: Math.max(1, Number(ordMatch[2])),
            text: ordMatch[3],
        };
    }
    return null;
}

function parseListBlock(lines: string[], startIndex: number, baseDepth = 0): { node: TipTapNode; nextIndex: number } {
    const rootInfo = matchListLine(lines[startIndex])!;
    const baseIndent = rootInfo.indent;

    const parseAtIndent = (
        idx: number,
        minIndent: number,
        kind: ListKind,
        listDepth: number,
        firstStart?: number,
    ): { node: TipTapNode; nextIndex: number } => {
        const items: TipTapNode[] = [];
        let i = idx;
        const atDepthCap = baseDepth + listDepth >= MAX_NESTING_DEPTH;

        while (i < lines.length) {
            const info = matchListLine(lines[i]);
            if (!info || info.indent < minIndent) break;
            if (!atDepthCap && info.indent === minIndent && info.kind !== kind) break;

            if (!atDepthCap && info.indent > minIndent && items.length > 0) {
                const nested = parseAtIndent(i, info.indent, info.kind, listDepth + 1, info.start);
                const prevItem = items[items.length - 1];
                prevItem.content = [...(prevItem.content ?? []), nested.node];
                i = nested.nextIndex;
                continue;
            }

            const itemContent: TipTapNode[] = paragraphNodes(info.text);
            i++;

            while (i < lines.length) {
                const nextInfo = matchListLine(lines[i]);
                if (nextInfo) {
                    if (!atDepthCap && nextInfo.indent > minIndent) {
                        const nested = parseAtIndent(i, nextInfo.indent, nextInfo.kind, listDepth + 1, nextInfo.start);
                        itemContent.push(nested.node);
                        i = nested.nextIndex;
                        continue;
                    }
                    break;
                }
                if (lines[i].trim() === '' && i + 1 < lines.length && matchListLine(lines[i + 1])) {
                    i++;
                    break;
                }
                break;
            }

            if (kind === 'task') {
                items.push({ type: 'taskItem', attrs: { checked: Boolean(info.checked) }, content: itemContent });
            } else {
                items.push({ type: 'listItem', content: itemContent });
            }
        }

        if (kind === 'task') return { node: { type: 'taskList', content: items }, nextIndex: i };
        if (kind === 'ordered') {
            return {
                node: { type: 'orderedList', attrs: { start: firstStart ?? 1 }, content: items },
                nextIndex: i,
            };
        }
        return { node: { type: 'bulletList', content: items }, nextIndex: i };
    };

    return parseAtIndent(startIndex, baseIndent, rootInfo.kind, 0, rootInfo.start);
}

function sanitizeSmartLinkDirectiveAttrs(raw: Record<string, unknown>): Record<string, unknown> | null {
    if (typeof raw.url !== 'string' || !isSafeUrl(raw.url)) return null;
    const iconUrl = typeof raw.icon_url === 'string' && isSafeUrl(raw.icon_url) ? raw.icon_url.trim() : null;
    const imageUrl = typeof raw.image_url === 'string' && isSafeUrl(raw.image_url) ? raw.image_url.trim() : null;
    return {
        url: raw.url.trim(),
        kind: typeof raw.kind === 'string' ? raw.kind.slice(0, 64) : 'generic',
        title: typeof raw.title === 'string' ? raw.title.slice(0, 500) : null,
        description: typeof raw.description === 'string' ? raw.description.slice(0, 1000) : null,
        site_name: typeof raw.site_name === 'string' ? raw.site_name.slice(0, 200) : null,
        icon_url: iconUrl,
        image_url: imageUrl,
        provider_label: typeof raw.provider_label === 'string' ? raw.provider_label.slice(0, 100) : null,
    };
}

function sanitizeMediaDirectiveAttrs(raw: Record<string, unknown>): Record<string, unknown> | null {
    if (typeof raw.src !== 'string' || !isSafeUrl(raw.src)) return null;
    const kind = raw.kind === 'image' || raw.kind === 'video' ? raw.kind : 'file';
    const assetId = typeof raw.asset_id === 'number' && Number.isFinite(raw.asset_id) ? raw.asset_id : null;
    return {
        src: raw.src.trim(),
        kind,
        filename: typeof raw.filename === 'string' ? raw.filename.slice(0, 500) : '',
        asset_id: assetId,
    };
}

function extractColonContainerLines(lines: string[], startIndex: number): { body: string[]; nextIndex: number } | null {
    const body: string[] = [];
    let depth = 1;
    let i = startIndex + 1;
    let inFence: { ch: string; len: number } | null = null;
    while (i < lines.length) {
        const line = lines[i];
        const t = line.trim();
        if (inFence) {
            body.push(line);
            const closeRe = new RegExp(`^\\s*${inFence.ch}{${inFence.len},}\\s*$`);
            if (closeRe.test(line)) inFence = null;
            i++;
            continue;
        }
        const fenceOpen = line.match(/^\s*(`{3,}|~{3,})\s*[A-Za-z0-9_+.-]*\s*$/);
        if (fenceOpen) {
            inFence = { ch: fenceOpen[1][0], len: fenceOpen[1].length };
            body.push(line);
            i++;
            continue;
        }
        if (t.startsWith(':::') && t.length > 3) {
            depth++;
        } else if (t === ':::') {
            depth--;
            if (depth === 0) {
                return { body, nextIndex: i + 1 };
            }
        }
        body.push(line);
        i++;
    }
    return null;
}

function sanitizeCodeMetaAttrs(raw: Record<string, unknown>): Record<string, unknown> {
    const out: Record<string, unknown> = {};
    if (typeof raw.filename === 'string' && raw.filename.trim()) {
        out.filename = raw.filename.trim().slice(0, 160);
    }
    if (raw.show_line_numbers === true) {
        out.show_line_numbers = true;
    }
    if (raw.word_wrap === true) {
        out.word_wrap = true;
    }
    return out;
}

function parseBlocks(lines: string[], depth = 0): TipTapNode[] {
    if (depth >= MAX_NESTING_DEPTH) {
        return lines
            .map((l) => l.trim())
            .filter(Boolean)
            .map((l) => ({ type: 'paragraph', content: [{ type: 'text', text: l }] }));
    }

    const blocks: TipTapNode[] = [];
    let i = 0;
    let pendingCodeMeta: Record<string, unknown> | null = null;

    while (i < lines.length) {
        const line = lines[i];
        const trimmed = line.trim();

        if (!trimmed) {
            i++;
            continue;
        }

        // Code block metadata directive <!-- code:{"filename":...} -->
        if (trimmed.startsWith('<!-- code:') && trimmed.endsWith('-->')) {
            try {
                const raw = JSON.parse(trimmed.slice(10, -3).trim()) as unknown;
                if (raw && typeof raw === 'object' && !Array.isArray(raw)) {
                    pendingCodeMeta = sanitizeCodeMetaAttrs(raw as Record<string, unknown>);
                }
            } catch {
                // ignore malformed code metadata comment
            }
            i++;
            continue;
        }

        const directiveBlock = parseBlockDirective(trimmed);
        if (directiveBlock) {
            pendingCodeMeta = null;
            blocks.push(directiveBlock);
            i++;
            continue;
        }

        // TOC directive
        if (trimmed === '[[toc]]' || trimmed === '<!-- compasify:toc -->') {
            pendingCodeMeta = null;
            blocks.push({ type: 'tocBlock' });
            i++;
            continue;
        }

        // Macro block directives <!-- macro:... {...} -->
        if (trimmed.startsWith('<!-- macro:') && trimmed.endsWith('-->')) {
            pendingCodeMeta = null;
            const inner = trimmed.slice(11, -3).trim();
            const spaceIdx = inner.search(/\s/);
            const macroName = spaceIdx === -1 ? inner : inner.slice(0, spaceIdx);
            const jsonStr = spaceIdx === -1 ? '{}' : inner.slice(spaceIdx + 1).trim();
            try {
                const raw = JSON.parse(jsonStr) as Record<string, unknown>;
                if (raw && typeof raw === 'object' && !Array.isArray(raw)) {
                    if (macroName === 'content-by-label') {
                        const scope =
                            raw.scope === 'all' || raw.scope === 'subtree' || raw.scope === 'space'
                                ? raw.scope
                                : 'space';
                        const limit =
                            typeof raw.limit === 'number' && Number.isFinite(raw.limit)
                                ? Math.min(50, Math.max(1, Math.floor(raw.limit)))
                                : 20;
                        blocks.push({
                            type: 'contentByLabel',
                            attrs: {
                                labels: sanitizeStringList(raw.labels, 20, 80),
                                scope,
                                ...(typeof raw.parent_page_id === 'number' && Number.isFinite(raw.parent_page_id)
                                    ? { parent_page_id: raw.parent_page_id }
                                    : {}),
                                limit,
                                show_excerpt: raw.show_excerpt === true,
                            },
                        });
                        i++;
                        continue;
                    }
                    if (macroName === 'page-properties-report') {
                        const limit =
                            typeof raw.limit === 'number' && Number.isFinite(raw.limit)
                                ? Math.min(50, Math.max(1, Math.floor(raw.limit)))
                                : 20;
                        blocks.push({
                            type: 'pagePropertiesReport',
                            attrs: {
                                labels: sanitizeStringList(raw.labels, 20, 80),
                                ...(typeof raw.parent_page_id === 'number' && Number.isFinite(raw.parent_page_id)
                                    ? { parent_page_id: raw.parent_page_id }
                                    : {}),
                                columns: sanitizeStringList(raw.columns, 20, 64),
                                limit,
                            },
                        });
                        i++;
                        continue;
                    }
                    if (macroName === 'inline-tasks-report') {
                        const scope =
                            raw.scope === 'all' || raw.scope === 'page' || raw.scope === 'mine' || raw.scope === 'space'
                                ? raw.scope
                                : 'space';
                        const status =
                            raw.status === 'pending' || raw.status === 'completed' || raw.status === 'all'
                                ? raw.status
                                : 'pending';
                        const limit =
                            typeof raw.limit === 'number' && Number.isFinite(raw.limit)
                                ? Math.min(100, Math.max(1, Math.floor(raw.limit)))
                                : 50;
                        blocks.push({
                            type: 'inlineTasksReport',
                            attrs: {
                                scope,
                                status,
                                ...(typeof raw.assignee_id === 'number' && Number.isFinite(raw.assignee_id)
                                    ? { assignee_id: raw.assignee_id }
                                    : {}),
                                limit,
                            },
                        });
                        i++;
                        continue;
                    }
                }
            } catch {
                // fall through
            }
            i++;
            continue;
        }

        // Standalone excerptInclude [[excerpt-include:123|Name]]
        const excerptIncMatch = trimmed.match(/^\[\[excerpt-include:(\d+)(?:\|([^\]]*))?\]\]$/);
        if (excerptIncMatch) {
            pendingCodeMeta = null;
            const excerptName = (excerptIncMatch[2] ?? '').trim().slice(0, 80);
            blocks.push({
                type: 'excerptInclude',
                attrs: {
                    page_id: Number(excerptIncMatch[1]),
                    ...(excerptName ? { excerpt_name: excerptName } : {}),
                    show_panel: true,
                },
            });
            i++;
            continue;
        }

        // Standalone pageEmbed [[page:123|Title]] wrapped in paragraph (inline node)
        const pageMatch = trimmed.match(/^\[\[page:(\d+)\|([^\]]*)\]\]$/);
        if (pageMatch) {
            blocks.push({
                type: 'paragraph',
                content: [
                    {
                        type: 'pageEmbed',
                        attrs: { page_id: Number(pageMatch[1]), title: pageMatch[2].trim() },
                    },
                ],
            });
            i++;
            continue;
        }

        // Round-trip smartLink / mediaEmbed directive
        if (trimmed.startsWith('<!-- smartlink:') && trimmed.endsWith('-->')) {
            try {
                const raw = JSON.parse(trimmed.slice(15, -3).trim()) as unknown;
                if (raw && typeof raw === 'object' && !Array.isArray(raw)) {
                    const safeAttrs = sanitizeSmartLinkDirectiveAttrs(raw as Record<string, unknown>);
                    if (safeAttrs) {
                        blocks.push({ type: 'smartLink', attrs: safeAttrs });
                        i++;
                        continue;
                    }
                }
            } catch {
                // fall through
            }
        }
        if (trimmed.startsWith('<!-- media:') && trimmed.endsWith('-->')) {
            try {
                const raw = JSON.parse(trimmed.slice(11, -3).trim()) as unknown;
                if (raw && typeof raw === 'object' && !Array.isArray(raw)) {
                    const safeAttrs = sanitizeMediaDirectiveAttrs(raw as Record<string, unknown>);
                    if (safeAttrs) {
                        blocks.push({ type: 'mediaEmbed', attrs: safeAttrs });
                        i++;
                        continue;
                    }
                }
            } catch {
                // fall through
            }
        }

        // Math block $$ ... $$
        if (trimmed.startsWith('$$')) {
            if (trimmed.length > 4 && trimmed.endsWith('$$')) {
                blocks.push({ type: 'mathBlock', attrs: { latex: trimmed.slice(2, -2).trim() } });
                i++;
                continue;
            }
            const body: string[] = [];
            const first = trimmed.slice(2).trim();
            if (first) body.push(first);
            i++;
            while (i < lines.length && !lines[i].trim().endsWith('$$')) {
                body.push(lines[i]);
                i++;
            }
            if (i < lines.length) {
                const tail = lines[i].trim().slice(0, -2).trim();
                if (tail) body.push(tail);
                i++;
            }
            blocks.push({ type: 'mathBlock', attrs: { latex: body.join('\n') } });
            continue;
        }

        // Fenced code block
        const fenceMatch = line.match(/^\s*(`{3,}|~{3,})\s*([A-Za-z0-9_+.-]*)\s*$/);
        if (fenceMatch) {
            const fenceChar = fenceMatch[1][0];
            const fenceLen = fenceMatch[1].length;
            const language = fenceMatch[2] || null;
            const codeMeta = pendingCodeMeta;
            pendingCodeMeta = null;
            const codeLines: string[] = [];
            i++;
            while (i < lines.length) {
                const closeMatch = lines[i].match(new RegExp(`^\\s*${fenceChar}{${fenceLen},}\\s*$`));
                if (closeMatch) {
                    i++;
                    break;
                }
                codeLines.push(lines[i]);
                i++;
            }
            const text = codeLines.join('\n');
            const drawio = language?.toLowerCase() === 'drawio' ? drawioBlockFromFence(text, codeMeta?.filename) : null;
            if (drawio) {
                blocks.push(drawio);
            } else if (language && language.toLowerCase() === 'mermaid') {
                blocks.push({
                    type: 'mermaidBlock',
                    attrs: { code: text.slice(0, 32768), view_mode: 'preview' },
                });
            } else {
                blocks.push({
                    type: 'codeBlock',
                    attrs: { language, ...codeMeta },
                    content: text ? [{ type: 'text', text }] : [],
                });
            }
            continue;
        }

        // <details> toggleBlock
        const detailsMatch = trimmed.match(/^<details(\s+open)?>/i);
        if (detailsMatch) {
            const open = Boolean(detailsMatch[1]);
            let title = '';
            const innerLines: string[] = [];
            i++;
            let nestedDetailsDepth = 1;
            while (i < lines.length && nestedDetailsDepth > 0) {
                const t = lines[i].trim();
                if (/^<details(\s+open)?>/i.test(t)) {
                    nestedDetailsDepth++;
                    innerLines.push(lines[i]);
                } else if (/^<\/details>/i.test(t)) {
                    nestedDetailsDepth--;
                    if (nestedDetailsDepth > 0) innerLines.push(lines[i]);
                } else if (!title && /^<summary>([\s\S]*)<\/summary>$/i.test(t)) {
                    title = t
                        .replace(/^<summary>/i, '')
                        .replace(/<\/summary>$/i, '')
                        .trim();
                } else {
                    innerLines.push(lines[i]);
                }
                i++;
            }
            const innerBlocks = parseBlocks(innerLines, depth + 1);
            blocks.push({
                type: 'toggleBlock',
                attrs: { title, open },
                content: innerBlocks.length > 0 ? innerBlocks : [{ type: 'paragraph' }],
            });
            continue;
        }

        // :::columns{count=2|3}
        if (trimmed.startsWith(':::columns')) {
            pendingCodeMeta = null;
            const container = extractColonContainerLines(lines, i);
            if (container) {
                const count = trimmed.includes('count=3') ? 3 : 2;
                const colNodes: TipTapNode[] = [];
                let j = 0;
                while (j < container.body.length) {
                    if (container.body[j].trim().startsWith(':::column')) {
                        const colContainer = extractColonContainerLines(container.body, j);
                        if (colContainer) {
                            const innerBlocks = parseBlocks(colContainer.body, depth + 1);
                            colNodes.push({
                                type: 'layoutColumn',
                                content: innerBlocks.length > 0 ? innerBlocks : [{ type: 'paragraph' }],
                            });
                            j = colContainer.nextIndex;
                            continue;
                        }
                    }
                    j++;
                }
                while (colNodes.length < count) {
                    colNodes.push({ type: 'layoutColumn', content: [{ type: 'paragraph' }] });
                }
                blocks.push({
                    type: 'layoutColumns',
                    attrs: { columns: count },
                    content: colNodes.slice(0, count),
                });
                i = container.nextIndex;
                continue;
            }
        }

        // :::tabs
        if (trimmed.startsWith(':::tabs')) {
            pendingCodeMeta = null;
            const container = extractColonContainerLines(lines, i);
            if (container) {
                const panels: TipTapNode[] = [];
                let j = 0;
                while (j < container.body.length && panels.length < 12) {
                    const tabHeader = container.body[j].trim();
                    if (tabHeader.startsWith(':::tab')) {
                        const titleMatch = tabHeader.match(/title="([^"]*)"/);
                        const langMatch = tabHeader.match(/language="([^"]*)"/);
                        const title = (titleMatch?.[1] ?? 'Tab').trim().slice(0, 80) || 'Tab';
                        const language = langMatch?.[1] ? sanitizeCodeLanguage(langMatch[1]) : null;
                        const tabContainer = extractColonContainerLines(container.body, j);
                        if (tabContainer) {
                            const innerBlocks = parseBlocks(tabContainer.body, depth + 1);
                            panels.push({
                                type: 'tabPanel',
                                attrs: { title, ...(language ? { language } : {}) },
                                content: innerBlocks.length > 0 ? innerBlocks : [{ type: 'paragraph' }],
                            });
                            j = tabContainer.nextIndex;
                            continue;
                        }
                    }
                    j++;
                }
                if (panels.length > 0) {
                    blocks.push({
                        type: 'tabsBlock',
                        attrs: { active_tab: 0 },
                        content: panels,
                    });
                }
                i = container.nextIndex;
                continue;
            }
        }

        // :::synced{"sync_group_id":"..."}
        const syncedAttrs = parseSyncedBlockAttrs(trimmed);
        const syncedContainer = syncedAttrs ? extractColonContainerLines(lines, i) : null;
        if (syncedAttrs && syncedContainer) {
            pendingCodeMeta = null;
            // The editor rejects a page where one synced block contains another.
            const inner = parseBlocks(syncedContainer.body, depth + 1).flatMap((n) =>
                n.type === 'syncedBlock' ? (n.content ?? []) : [n],
            );
            blocks.push({
                type: 'syncedBlock',
                attrs: syncedAttrs,
                content: inner.length > 0 ? inner : [{ type: 'paragraph' }],
            });
            i = syncedContainer.nextIndex;
            continue;
        }

        // :::excerpt{name="..." hidden=false}
        if (trimmed.startsWith(':::excerpt')) {
            pendingCodeMeta = null;
            const container = extractColonContainerLines(lines, i);
            if (container) {
                const nameMatch = trimmed.match(/name="([^"]*)"/);
                const name = nameMatch?.[1]?.trim().slice(0, 80) || undefined;
                const hidden = trimmed.includes('hidden=true');
                const innerBlocks = parseBlocks(container.body, depth + 1);
                blocks.push({
                    type: 'excerpt',
                    attrs: { ...(name ? { name } : {}), hidden },
                    content: innerBlocks.length > 0 ? innerBlocks : [{ type: 'paragraph' }],
                });
                i = container.nextIndex;
                continue;
            }
        }

        // :::toggle{title="..."}
        const colonToggle = trimmed.match(/^:::toggle(?:\{title="([^"]*)"(?:\s+open=(true|false))?\})?\s*$/);
        if (colonToggle) {
            pendingCodeMeta = null;
            const title = colonToggle[1] ?? '';
            const open = colonToggle[2] !== 'false';
            const container = extractColonContainerLines(lines, i);
            if (container) {
                const innerBlocks = parseBlocks(container.body, depth + 1);
                blocks.push({
                    type: 'toggleBlock',
                    attrs: { title, open },
                    content: innerBlocks.length > 0 ? innerBlocks : [{ type: 'paragraph' }],
                });
                i = container.nextIndex;
                continue;
            }
        }

        // ATX Heading
        const headingMatch = line.match(/^(#{1,6})\s+(.+?)\s*#*$/);
        if (headingMatch) {
            const rawInline = parseInline(headingMatch[2]);
            const headingContent = rawInline.filter((n) => n.type !== 'excerptInclude' && n.type !== 'mathBlock');
            const lifted = rawInline.filter((n) => n.type === 'excerptInclude' || n.type === 'mathBlock');
            blocks.push({
                type: 'heading',
                attrs: { level: headingMatch[1].length },
                content: headingContent,
            });
            blocks.push(...lifted);
            i++;
            continue;
        }

        // Horizontal rule
        if (/^\s*([-*_])(?:\s*\1){2,}\s*$/.test(line) && !matchListLine(line)) {
            blocks.push({ type: 'horizontalRule' });
            i++;
            continue;
        }

        // Standalone image ![alt](src "title")
        const imgMatch = trimmed.match(/^!\[([^\]]*)\]\(([^)\s]+)(?:\s+"([^"]*)")?\)$/);
        if (imgMatch && isSafeUrl(imgMatch[2])) {
            blocks.push({
                type: 'image',
                attrs: {
                    src: imgMatch[2],
                    alt: imgMatch[1] || null,
                    title: imgMatch[3] || null,
                },
            });
            i++;
            continue;
        }

        // Footnote definition [^id]: body
        const fnMatch = line.match(/^\[\^([A-Za-z0-9_-]{1,64})\]:\s*(.*)$/);
        if (fnMatch) {
            const id = fnMatch[1];
            const bodyLines: string[] = [fnMatch[2]];
            i++;
            while (i < lines.length && (/^(\s{2,}|\t)/.test(lines[i]) || lines[i].trim() === '')) {
                if (lines[i].trim() === '' && (i + 1 >= lines.length || !/^(\s{2,}|\t)/.test(lines[i + 1]))) break;
                bodyLines.push(lines[i].replace(/^(\s{2,4}|\t)/, ''));
                i++;
            }
            const inner = parseBlocks(bodyLines, depth + 1);
            blocks.push({
                type: 'footnoteDefinition',
                attrs: { id },
                content: inner.length > 0 ? inner : [{ type: 'paragraph' }],
            });
            continue;
        }

        // Blockquote or Callout (> [!NOTE] ...)
        if (/^>\s?/.test(line)) {
            const quoteLines: string[] = [];
            while (i < lines.length && /^>\s?/.test(lines[i])) {
                quoteLines.push(lines[i].replace(/^>\s?/, ''));
                i++;
            }
            const calloutHead = quoteLines[0]?.match(
                /^\[!(NOTE|INFO|TIP|WARNING|CAUTION|DANGER|SUCCESS|NEUTRAL)\]\s*(.*)$/i,
            );
            if (calloutHead) {
                const tone = directiveToTone(calloutHead[1]);
                let icon = CALLOUT_DEFAULT_ICONS[tone];
                const rest = quoteLines.slice(1);
                if (calloutHead[2].trim()) rest.unshift(calloutHead[2].trim());
                if (rest[0]) {
                    const iconMatch = rest[0].trim().match(/^<!--\s*callout:icon=([^\s]+)\s*-->$/);
                    if (iconMatch) {
                        icon = iconMatch[1].slice(0, 16);
                        rest.shift();
                    }
                }
                const inner = parseBlocks(rest, depth + 1);
                blocks.push({
                    type: 'callout',
                    attrs: { tone, icon },
                    content: inner.length > 0 ? inner : [{ type: 'paragraph' }],
                });
            } else {
                const inner = parseBlocks(quoteLines, depth + 1);
                blocks.push({
                    type: 'blockquote',
                    content: inner.length > 0 ? inner : [{ type: 'paragraph' }],
                });
            }
            continue;
        }

        // GFM Table
        if (trimmed.includes('|') && i + 1 < lines.length && isTableSeparator(lines[i + 1])) {
            const headerCells = splitTableRow(lines[i]).map((cell) => ({
                type: 'tableHeader',
                attrs: { colspan: 1, rowspan: 1 },
                content: paragraphNodes(cell),
            }));
            const rows: TipTapNode[] = [{ type: 'tableRow', content: headerCells }];
            i += 2;
            while (i < lines.length && lines[i].trim().includes('|') && lines[i].trim() !== '') {
                const rowCells = splitTableRow(lines[i]);
                while (rowCells.length < headerCells.length) rowCells.push('');
                rows.push({
                    type: 'tableRow',
                    content: rowCells.slice(0, headerCells.length).map((cell) => ({
                        type: 'tableCell',
                        attrs: { colspan: 1, rowspan: 1 },
                        content: paragraphNodes(cell),
                    })),
                });
                i++;
            }
            blocks.push({ type: 'table', content: rows });
            continue;
        }

        // Lists (bullet / ordered / task)
        if (matchListLine(line)) {
            const { node, nextIndex } = parseListBlock(lines, i, depth);
            blocks.push(node);
            i = nextIndex;
            continue;
        }

        // Paragraph (consume consecutive non-block lines)
        pendingCodeMeta = null;
        const paraLines: string[] = [line];
        i++;
        while (
            i < lines.length &&
            lines[i].trim() !== '' &&
            !/^(#{1,6}\s|>\s?|`{3,}|~{3,}|<details|:::(columns|tabs|excerpt|toggle|synced)|\[\[toc\]\]|\[\[page:\d+\||\[\[excerpt-include:\d+|<!-- (smartlink|media|code|macro|block):|\$\$|\[\^)/.test(
                lines[i].trim(),
            ) &&
            !matchListLine(lines[i])
        ) {
            if (lines[i].trim().includes('|') && i + 1 < lines.length && isTableSeparator(lines[i + 1])) break;
            paraLines.push(lines[i]);
            i++;
        }
        // Two trailing spaces are Markdown's own line break.
        const paragraphText = paraLines
            .map((l, idx) => (idx < paraLines.length - 1 && / {2,}$/.test(l) ? `${l.trimEnd()}<br>` : `${l} `))
            .join('')
            .slice(0, -1);
        blocks.push(...paragraphNodes(paragraphText));
    }

    return blocks;
}

export function markdownToTipTap(markdown: string): TipTapDoc {
    const clean = stripFrontmatter(markdown);
    const content = parseBlocks(clean.split(/\r?\n/));
    return {
        type: 'doc',
        content: content.length > 0 ? content : [{ type: 'paragraph' }],
    };
}

function strAttr(attrs: Record<string, unknown> | undefined, key: string, fallback = ''): string {
    const val = attrs?.[key];
    if (typeof val === 'string') return val;
    if (typeof val === 'number' || typeof val === 'boolean') return String(val);
    return fallback;
}

function serializeInline(nodes: TipTapNode[] | undefined, clean: boolean): string {
    if (!nodes) return '';
    const serializeNode = (node: TipTapNode): string => {
        switch (node.type) {
            case 'text': {
                // Clean output is the text as last approved, without suggestion markup.
                if (clean && node.marks?.some((mark) => mark.type === 'suggestionInsert')) return '';
                let out = node.text ?? '';
                for (const mark of node.marks ?? []) {
                    if (mark.type === 'code') out = `\`${out}\``;
                    else if (mark.type === 'bold') out = `**${out}**`;
                    else if (mark.type === 'italic') out = `*${out}*`;
                    else if (mark.type === 'strike') out = `~~${out}~~`;
                    else if (mark.type === 'underline') out = `<u>${out}</u>`;
                    else if (mark.type === 'subscript') out = `<sub>${out}</sub>`;
                    else if (mark.type === 'superscript') out = `<sup>${out}</sup>`;
                    else if (mark.type === 'highlight') {
                        const color =
                            typeof mark.attrs?.color === 'string' && isSafeCssColor(mark.attrs.color)
                                ? mark.attrs.color.trim()
                                : '';
                        out = color ? `<mark data-color="${color}">${out}</mark>` : `<mark>${out}</mark>`;
                    } else if (mark.type === 'textStyle') {
                        const color =
                            typeof mark.attrs?.color === 'string' && isSafeCssColor(mark.attrs.color)
                                ? mark.attrs.color.trim()
                                : '';
                        if (color) out = `<span style="color:${color}">${out}</span>`;
                    } else if (mark.type === 'link') {
                        const href = typeof mark.attrs?.href === 'string' ? mark.attrs.href : '';
                        if (href) out = `[${out}](${href})`;
                    }
                }
                return out;
            }
            case 'hardBreak':
                return clean ? '  \n' : '<br>';
            case 'issueEmbed': {
                const key = strAttr(node.attrs, 'issue_key');
                return clean ? key : `[[issue:${key}]]`;
            }
            case 'pageEmbed': {
                const id = Number(node.attrs?.page_id ?? 0);
                const title = strAttr(node.attrs, 'title');
                return clean ? `[${title || `Page #${id}`}](/docs/${id})` : `[[page:${id}|${title}]]`;
            }
            case 'mention': {
                const id = strAttr(node.attrs, 'id');
                const label = strAttr(node.attrs, 'label', id);
                if (clean) return `@${label}`;
                const type = node.attrs?.type === 'team' ? 'team' : 'user';
                const handle = strAttr(node.attrs, 'handle');
                return `[[mention:${type}|${id}|${label}${handle ? `|${handle}` : ''}]]`;
            }
            case 'statusBadge': {
                const label = strAttr(node.attrs, 'label');
                const color = strAttr(node.attrs, 'color', 'neutral');
                return clean ? `[${label}]` : `<!-- status:${color}|${label} -->`;
            }
            case 'dateInline': {
                const date = strAttr(node.attrs, 'date');
                if (!isValidIsoDate(date)) return '';
                return clean ? date : `<!-- date:${date} -->`;
            }
            case 'anchor': {
                const id = strAttr(node.attrs, 'id');
                if (!isSafeAnchorId(id)) return '';
                return clean ? '' : `<!-- anchor:${id} -->`;
            }
            case 'excerptInclude': {
                const pageId = Number(node.attrs?.page_id ?? 0);
                const excerptName = strAttr(node.attrs, 'excerpt_name').trim();
                if (!pageId) return '';
                return excerptName ? `[[excerpt-include:${pageId}|${excerptName}]]` : `[[excerpt-include:${pageId}]]`;
            }
            case 'mathInline':
                return `$${strAttr(node.attrs, 'latex')}$`;
            case 'footnoteReference':
                return `[^${strAttr(node.attrs, 'id', '1')}]`;
            case 'image': {
                const src = strAttr(node.attrs, 'src');
                const alt = strAttr(node.attrs, 'alt');
                return `![${alt}](${src})`;
            }
            default:
                return serializeInline(node.content, clean);
        }
    };
    return nodes
        .map((node) => {
            const out = serializeNode(node);
            return clean || !out || node.type === 'hardBreak' ? out : wrapAnnotations(out, node.marks);
        })
        .join('');
}

function serializeList(node: TipTapNode, depth: number, clean: boolean): string {
    const indent = '  '.repeat(depth);
    const items = node.content ?? [];
    const start = Number(node.attrs?.start ?? 1);

    return items
        .map((item, idx) => {
            const prefix =
                node.type === 'taskList'
                    ? `- [${item.attrs?.checked ? 'x' : ' '}] `
                    : node.type === 'orderedList'
                      ? `${start + idx}. `
                      : '- ';
            const children = item.content ?? [];
            const first = children[0];
            const firstLine = first ? serializeInline(first.content, clean) : '';
            const restLines = children
                .slice(1)
                .map((child) => {
                    if (child.type === 'bulletList' || child.type === 'orderedList' || child.type === 'taskList') {
                        return serializeList(child, depth + 1, clean);
                    }
                    return `${indent}  ${serializeBlock(child, clean).replace(/\n/g, `\n${indent}  `)}`;
                })
                .filter(Boolean);
            return [`${indent}${prefix}${firstLine}`, ...restLines].join('\n');
        })
        .join('\n');
}

/** Markdown cells hold one line of inline text and cannot span rows or columns. */
function fitsMarkdownTable(rows: TipTapNode[]): boolean {
    return rows.every((row) =>
        (row.content ?? []).every((cell) => {
            const blocks = cell.content ?? [];
            return (
                Number(cell.attrs?.colspan ?? 1) === 1 &&
                Number(cell.attrs?.rowspan ?? 1) === 1 &&
                blocks.length <= 1 &&
                blocks.every((b) => b.type === 'paragraph')
            );
        }),
    );
}

function serializeTable(node: TipTapNode, clean: boolean): string {
    const rows = node.content ?? [];
    if (rows.length === 0) return '';
    if (!clean && !fitsMarkdownTable(rows)) return serializeBlockDirective(node);
    const matrix = rows.map((r) =>
        (r.content ?? []).map((cell) =>
            (cell.content ?? [])
                .map((b) => serializeInline(b.content, clean))
                .join(' ')
                .replace(/\|/g, '\\|')
                .replace(/\r?\n+/g, ' ')
                .trim(),
        ),
    );
    const cols = Math.max(...matrix.map((r) => r.length), 1);
    const padRow = (r: string[]) => {
        const copy = [...r];
        while (copy.length < cols) copy.push('');
        return `| ${copy.join(' | ')} |`;
    };
    const header = padRow(matrix[0]);
    const sep = `| ${Array.from({ length: cols }, () => '---').join(' | ')} |`;
    const body = matrix.slice(1).map(padRow);
    return [header, sep, ...body].join('\n');
}

function serializeBlock(node: TipTapNode, clean: boolean): string {
    switch (node.type) {
        case 'paragraph':
            return serializeInline(node.content, clean);
        case 'heading': {
            const level = Math.min(6, Math.max(1, Number(node.attrs?.level ?? 1)));
            return `${'#'.repeat(level)} ${serializeInline(node.content, clean)}`;
        }
        case 'horizontalRule':
            return '---';
        case 'codeBlock': {
            const lang = typeof node.attrs?.language === 'string' && node.attrs.language ? node.attrs.language : '';
            const code = (node.content ?? []).map((c) => c.text ?? '').join('');
            const fence = code.includes('```') ? '````' : '```';
            if (lang.toLowerCase() === 'mermaid') {
                return `${fence}mermaid\n${code}\n${fence}`;
            }
            const meta: Record<string, unknown> = {};
            if (typeof node.attrs?.filename === 'string' && node.attrs.filename.trim()) {
                meta.filename = node.attrs.filename.trim();
            }
            if (node.attrs?.show_line_numbers === true) meta.show_line_numbers = true;
            if (node.attrs?.word_wrap === true) meta.word_wrap = true;
            const fenced = `${fence}${lang}\n${code}\n${fence}`;
            if (!clean && Object.keys(meta).length > 0) {
                return `<!-- code:${JSON.stringify(meta)} -->\n${fenced}`;
            }
            return fenced;
        }
        case 'drawioBlock': {
            const xml = strAttr(node.attrs, 'xml');
            const title = strAttr(node.attrs, 'title');
            const fence = xml.includes('```') ? '~~~~' : '```';
            const fenced = `${fence}drawio\n${xml}\n${fence}`;
            return !clean && title ? `<!-- code:${JSON.stringify({ filename: title })} -->\n${fenced}` : fenced;
        }
        case 'mermaidBlock': {
            const code = strAttr(node.attrs, 'code');
            const fence = code.includes('```') ? '````' : '```';
            return `${fence}mermaid\n${code}\n${fence}`;
        }
        case 'layoutColumns': {
            const cols = Number(node.attrs?.columns ?? 2) === 3 ? 3 : 2;
            const inner = (node.content ?? [])
                .filter((c) => c.type === 'layoutColumn')
                .map((col) => `:::column\n${serializeBlocks(col.content, clean)}\n:::`)
                .join('\n');
            return `:::columns{count=${cols}}\n${inner}\n:::`;
        }
        case 'tabsBlock': {
            const inner = (node.content ?? [])
                .filter((c) => c.type === 'tabPanel')
                .map((panel) => {
                    const title = strAttr(panel.attrs, 'title', 'Tab').replace(/"/g, "'");
                    const lang =
                        typeof panel.attrs?.language === 'string' && panel.attrs.language.trim()
                            ? ` language="${panel.attrs.language.trim()}"`
                            : '';
                    return `:::tab{title="${title}"${lang}}\n${serializeBlocks(panel.content, clean)}\n:::`;
                })
                .join('\n');
            return `:::tabs\n${inner}\n:::`;
        }
        case 'excerpt': {
            const name = strAttr(node.attrs, 'name').trim().replace(/"/g, "'");
            const hidden = node.attrs?.hidden === true;
            const attrsParts = [name ? `name="${name}"` : '', `hidden=${hidden}`].filter(Boolean).join(' ');
            const inner = serializeBlocks(node.content, clean);
            return `:::excerpt{${attrsParts}}\n${inner}\n:::`;
        }
        case 'excerptInclude': {
            const pageId = Number(node.attrs?.page_id ?? 0);
            const excerptName = strAttr(node.attrs, 'excerpt_name').trim();
            if (!pageId) return '';
            return excerptName ? `[[excerpt-include:${pageId}|${excerptName}]]` : `[[excerpt-include:${pageId}]]`;
        }
        case 'contentByLabel':
            return clean ? '' : `<!-- macro:content-by-label ${JSON.stringify(node.attrs ?? {})} -->`;
        case 'pagePropertiesReport':
            return clean ? '' : `<!-- macro:page-properties-report ${JSON.stringify(node.attrs ?? {})} -->`;
        case 'inlineTasksReport':
            return clean ? '' : `<!-- macro:inline-tasks-report ${JSON.stringify(node.attrs ?? {})} -->`;
        case 'inlineDatabase':
        case 'cqlIssuesBlock':
        case 'openApiBlock':
            return clean ? '' : serializeBlockDirective(node);
        case 'syncedBlock': {
            const inner = serializeBlocks(node.content, clean);
            return clean ? inner : `:::synced${JSON.stringify(node.attrs ?? {})}\n${inner}\n:::`;
        }
        case 'blockquote': {
            const inner = serializeBlocks(node.content, clean);
            return inner
                .split('\n')
                .map((l) => (l ? `> ${l}` : '>'))
                .join('\n');
        }
        case 'callout': {
            const tone = typeof node.attrs?.tone === 'string' ? node.attrs.tone : 'info';
            const directive = TONE_TO_DIRECTIVE[tone] ?? 'NOTE';
            const icon = typeof node.attrs?.icon === 'string' ? node.attrs.icon : '';
            const customIcon = icon && icon !== CALLOUT_DEFAULT_ICONS[tone] ? `<!-- callout:icon=${icon} -->` : '';
            const inner = serializeBlocks(node.content, clean);
            const lines = [`> [!${directive}]`];
            if (customIcon && !clean) lines.push(`> ${customIcon}`);
            for (const l of inner.split('\n')) {
                lines.push(l ? `> ${l}` : '>');
            }
            return lines.join('\n');
        }
        case 'toggleBlock': {
            const title = strAttr(node.attrs, 'title');
            const openAttr = node.attrs?.open === false ? '' : ' open';
            const inner = serializeBlocks(node.content, clean);
            return `<details${openAttr}>\n<summary>${title}</summary>\n\n${inner}\n\n</details>`;
        }
        case 'tocBlock':
            return '[[toc]]';
        case 'pageEmbed': {
            const id = Number(node.attrs?.page_id ?? 0);
            const title = strAttr(node.attrs, 'title');
            return clean ? `[${title || `Page #${id}`}](/docs/${id})` : `[[page:${id}|${title}]]`;
        }
        case 'image': {
            const src = strAttr(node.attrs, 'src');
            const alt = strAttr(node.attrs, 'alt');
            const title = typeof node.attrs?.title === 'string' && node.attrs.title ? ` "${node.attrs.title}"` : '';
            return `![${alt}](${src}${title})`;
        }
        case 'mediaEmbed': {
            const src = strAttr(node.attrs, 'src');
            const filename = strAttr(node.attrs, 'filename', src);
            if (clean) return `[${filename}](${src})`;
            return `<!-- media:${JSON.stringify(node.attrs ?? {})} -->`;
        }
        case 'smartLink': {
            const url = strAttr(node.attrs, 'url');
            const title = strAttr(node.attrs, 'title', url);
            if (clean) return `[${title}](${url})`;
            return `<!-- smartlink:${JSON.stringify(node.attrs ?? {})} -->`;
        }
        case 'mathBlock':
            return `$$\n${strAttr(node.attrs, 'latex')}\n$$`;
        case 'footnoteDefinition': {
            const id = strAttr(node.attrs, 'id', '1');
            const inner = serializeBlocks(node.content, clean);
            const lines = inner.split('\n');
            return [`[^${id}]: ${lines[0] ?? ''}`, ...lines.slice(1).map((l) => `  ${l}`)].join('\n');
        }
        case 'bulletList':
        case 'orderedList':
        case 'taskList':
            return serializeList(node, 0, clean);
        case 'table':
            return serializeTable(node, clean);
        default:
            return node.content ? serializeBlocks(node.content, clean) : '';
    }
}

function serializeBlocks(nodes: TipTapNode[] | undefined, clean: boolean): string {
    if (!nodes || nodes.length === 0) return '';
    return nodes
        .map((n) => serializeBlock(n, clean))
        .join('\n\n')
        .trimEnd();
}

export function tipTapToMarkdown(doc: TipTapDoc | null | undefined, options?: { clean?: boolean }): string {
    if (!doc) return '';
    const root = doc as unknown as TipTapNode;
    if (root.type === 'doc') {
        return serializeBlocks(root.content, Boolean(options?.clean));
    }
    return serializeBlock(root, Boolean(options?.clean));
}

export function tipTapSliceToMarkdown(slice: Slice): string {
    const jsonNodes: TipTapNode[] = [];
    slice.content.forEach((child: PmNode) => {
        jsonNodes.push(child.toJSON() as TipTapNode);
    });
    if (jsonNodes.length === 1 && jsonNodes[0].type === 'paragraph') {
        return serializeInline(jsonNodes[0].content, true);
    }
    if (jsonNodes.every((n) => INLINE_NODE_TYPES.has(n.type))) {
        return serializeInline(jsonNodes, true);
    }
    return serializeBlocks(jsonNodes, true);
}

const BLOCK_CONTAINER_TYPES = new Set([
    'doc',
    'blockquote',
    'callout',
    'toggleBlock',
    'layoutColumn',
    'tabPanel',
    'excerpt',
    'listItem',
    'taskItem',
    'tableHeader',
    'tableCell',
    'footnoteDefinition',
]);

function normalizeNodeTree(node: TipTapNode): TipTapNode {
    if (!Array.isArray(node.content)) return node;
    const nextContent = node.content.flatMap((child): TipTapNode[] => {
        const normalizedChild = normalizeNodeTree(child);
        if (BLOCK_CONTAINER_TYPES.has(node.type)) {
            if (normalizedChild.type === 'pageEmbed') {
                return [{ type: 'paragraph', content: [normalizedChild] }];
            }
            if (
                normalizedChild.type === 'paragraph' &&
                normalizedChild.content?.some((c) => c.type === 'excerptInclude' || c.type === 'mathBlock')
            ) {
                return splitInlineBlockMacros(normalizedChild.content);
            }
        }
        return [normalizedChild];
    });
    return { ...node, content: nextContent };
}

export function normalizeDocContent(doc: TipTapDoc | null | undefined): TipTapDoc {
    if (!doc || typeof doc !== 'object') {
        return { type: 'doc', content: [{ type: 'paragraph' }] };
    }
    const normalized = normalizeNodeTree(doc as unknown as TipTapNode);
    if (!Array.isArray(normalized.content) || normalized.content.length === 0) {
        return { ...normalized, type: 'doc', content: [{ type: 'paragraph' }] };
    }
    return normalized as unknown as TipTapDoc;
}

function domNodeToTipTap(el: Element): TipTapNode[] {
    const tag = el.tagName.toLowerCase();
    if (['script', 'style', 'iframe', 'object', 'embed', 'svg', 'noscript'].includes(tag)) return [];

    const childrenBlocks = (): TipTapNode[] => {
        const out: TipTapNode[] = [];
        el.childNodes.forEach((child) => {
            if (child.nodeType === 3) {
                const txt = child.textContent?.trim();
                if (txt) out.push({ type: 'paragraph', content: [{ type: 'text', text: txt }] });
            } else if (child.nodeType === 1) {
                out.push(...domNodeToTipTap(child as Element));
            }
        });
        return out;
    };

    const childrenInline = (activeMarks: TipTapMark[] = []): TipTapNode[] => {
        const out: TipTapNode[] = [];
        el.childNodes.forEach((child) => {
            if (child.nodeType === 3) {
                const text = child.textContent ?? '';
                if (text)
                    out.push(activeMarks.length ? { type: 'text', text, marks: activeMarks } : { type: 'text', text });
            } else if (child.nodeType === 1) {
                const c = child as Element;
                const ct = c.tagName.toLowerCase();
                if (ct === 'br') out.push({ type: 'hardBreak' });
                else if (ct === 'strong' || ct === 'b')
                    out.push(...extractInlineDom(c, [...activeMarks, { type: 'bold' }]));
                else if (ct === 'em' || ct === 'i')
                    out.push(...extractInlineDom(c, [...activeMarks, { type: 'italic' }]));
                else if (ct === 's' || ct === 'del' || ct === 'strike')
                    out.push(...extractInlineDom(c, [...activeMarks, { type: 'strike' }]));
                else if (ct === 'code') out.push(...extractInlineDom(c, [...activeMarks, { type: 'code' }]));
                else if (ct === 'sub') out.push(...extractInlineDom(c, [...activeMarks, { type: 'subscript' }]));
                else if (ct === 'sup') out.push(...extractInlineDom(c, [...activeMarks, { type: 'superscript' }]));
                else if (ct === 'mark') {
                    const color = c.getAttribute('data-color') ?? '';
                    const mark: TipTapMark = isSafeCssColor(color)
                        ? { type: 'highlight', attrs: { color: color.trim() } }
                        : { type: 'highlight' };
                    out.push(...extractInlineDom(c, [...activeMarks, mark]));
                } else if (ct === 'time' && c.hasAttribute('data-date-inline')) {
                    const date = c.getAttribute('data-date-inline') ?? '';
                    if (isValidIsoDate(date)) out.push({ type: 'dateInline', attrs: { date: date.trim() } });
                } else if (ct === 'span' && c.hasAttribute('data-anchor-node')) {
                    const id = c.getAttribute('data-anchor-node') ?? '';
                    if (isSafeAnchorId(id)) out.push({ type: 'anchor', attrs: { id: id.trim() } });
                } else if (ct === 'a') {
                    const href = c.getAttribute('href') ?? '';
                    const marks = isSafeUrl(href) ? [...activeMarks, { type: 'link', attrs: { href } }] : activeMarks;
                    out.push(...extractInlineDom(c, marks));
                } else {
                    out.push(...extractInlineDom(c, activeMarks));
                }
            }
        });
        return out;
    };

    function extractInlineDom(target: Element, marks: TipTapMark[]): TipTapNode[] {
        const res: TipTapNode[] = [];
        target.childNodes.forEach((child) => {
            if (child.nodeType === 3) {
                const text = child.textContent ?? '';
                if (text) res.push(marks.length ? { type: 'text', text, marks } : { type: 'text', text });
            } else if (child.nodeType === 1) {
                const c = child as Element;
                const ct = c.tagName.toLowerCase();
                if (ct === 'br') res.push({ type: 'hardBreak' });
                else if (ct === 'strong' || ct === 'b') res.push(...extractInlineDom(c, [...marks, { type: 'bold' }]));
                else if (ct === 'em' || ct === 'i') res.push(...extractInlineDom(c, [...marks, { type: 'italic' }]));
                else if (ct === 's' || ct === 'del') res.push(...extractInlineDom(c, [...marks, { type: 'strike' }]));
                else if (ct === 'code') res.push(...extractInlineDom(c, [...marks, { type: 'code' }]));
                else if (ct === 'sub') res.push(...extractInlineDom(c, [...marks, { type: 'subscript' }]));
                else if (ct === 'sup') res.push(...extractInlineDom(c, [...marks, { type: 'superscript' }]));
                else if (ct === 'mark') {
                    const color = c.getAttribute('data-color') ?? '';
                    const mark: TipTapMark = isSafeCssColor(color)
                        ? { type: 'highlight', attrs: { color: color.trim() } }
                        : { type: 'highlight' };
                    res.push(...extractInlineDom(c, [...marks, mark]));
                } else if (ct === 'a') {
                    const href = c.getAttribute('href') ?? '';
                    const nextMarks = isSafeUrl(href) ? [...marks, { type: 'link', attrs: { href } }] : marks;
                    res.push(...extractInlineDom(c, nextMarks));
                } else {
                    res.push(...extractInlineDom(c, marks));
                }
            }
        });
        return res;
    }

    if (/^h[1-6]$/.test(tag)) {
        return [{ type: 'heading', attrs: { level: Number(tag[1]) }, content: childrenInline() }];
    }
    if (tag === 'p') return [{ type: 'paragraph', content: childrenInline() }];
    if (tag === 'hr') return [{ type: 'horizontalRule' }];
    if (tag === 'pre') {
        const codeEl = el.querySelector('code');
        const cls = codeEl?.getAttribute('class') ?? '';
        const langMatch = cls.match(/language-([A-Za-z0-9_+.-]+)/);
        const text = (codeEl ?? el).textContent ?? '';
        const drawio = el.hasAttribute('data-drawio')
            ? drawioBlockFromFence(text, el.getAttribute('data-title'))
            : null;
        if (drawio) return [drawio];
        if (el.hasAttribute('data-mermaid') || langMatch?.[1]?.toLowerCase() === 'mermaid') {
            return [{ type: 'mermaidBlock', attrs: { code: text.slice(0, 32768), view_mode: 'preview' } }];
        }
        return [
            {
                type: 'codeBlock',
                attrs: { language: langMatch?.[1] ?? null },
                content: text ? [{ type: 'text', text }] : [],
            },
        ];
    }
    if (tag === 'blockquote') {
        const inner = childrenBlocks();
        return [{ type: 'blockquote', content: inner.length ? inner : [{ type: 'paragraph' }] }];
    }
    if (tag === 'ul' || tag === 'ol') {
        const items: TipTapNode[] = [];
        let isTask = false;
        Array.from(el.children).forEach((li) => {
            if (li.tagName.toLowerCase() !== 'li') return;
            const cb = li.querySelector('input[type="checkbox"]');
            if (cb) {
                isTask = true;
                items.push({
                    type: 'taskItem',
                    attrs: { checked: (cb as HTMLInputElement).checked || cb.hasAttribute('checked') },
                    content: [{ type: 'paragraph', content: extractInlineDom(li, []) }],
                });
            } else {
                items.push({ type: 'listItem', content: [{ type: 'paragraph', content: extractInlineDom(li, []) }] });
            }
        });
        return [{ type: isTask ? 'taskList' : tag === 'ol' ? 'orderedList' : 'bulletList', content: items }];
    }
    if (tag === 'img') {
        const src = el.getAttribute('src') ?? '';
        return isSafeUrl(src) ? [{ type: 'image', attrs: { src, alt: el.getAttribute('alt') } }] : [];
    }
    if (tag === 'table') {
        const rows = Array.from(el.querySelectorAll('tr')).map((tr) => ({
            type: 'tableRow',
            content: Array.from(tr.children)
                .filter((c) => ['th', 'td'].includes(c.tagName.toLowerCase()))
                .map((cell) => ({
                    type: cell.tagName.toLowerCase() === 'th' ? 'tableHeader' : 'tableCell',
                    content: [{ type: 'paragraph', content: extractInlineDom(cell, []) }],
                })),
        }));
        return rows.length ? [{ type: 'table', content: rows }] : [];
    }
    if (tag === 'div' && el.hasAttribute('data-callout')) {
        const tone = el.getAttribute('data-callout-tone') ?? 'info';
        const icon = el.getAttribute('data-callout-icon') ?? CALLOUT_DEFAULT_ICONS[tone];
        return [{ type: 'callout', attrs: { tone, icon }, content: childrenBlocks() }];
    }
    if (tag === 'details') {
        const summary = el.querySelector('summary')?.textContent?.trim() ?? '';
        return [
            {
                type: 'toggleBlock',
                attrs: { title: summary, open: el.hasAttribute('open') },
                content: childrenBlocks(),
            },
        ];
    }
    return childrenBlocks();
}

export function htmlFragmentToMarkdown(html: string, _editorDoc?: TipTapDoc): string {
    if (!html.trim()) return '';
    if (typeof DOMParser !== 'undefined') {
        const parsed = new DOMParser().parseFromString(html, 'text/html');
        const content = domNodeToTipTap(parsed.body);
        return tipTapToMarkdown({ type: 'doc', content }, { clean: true });
    }
    return html.replace(/<[^>]+>/g, '').trim();
}
