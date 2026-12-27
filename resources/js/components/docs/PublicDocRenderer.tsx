import { Link } from '@inertiajs/react';
import { ChevronDown, FileText, Lock } from 'lucide-react';
import React, { useState } from 'react';
import { RenderedDrawioBlock } from '@/components/docs/DrawioDiagram';
import { useTranslation } from '@/i18n';
import { headingSlug } from '@/lib/docsApi';
import type { TipTapDoc } from '@/types/docs';
import { DocPageIcon } from '@/components/icons/DocsIcons';

type DocNode = {
    type?: string;
    text?: string;
    attrs?: Record<string, unknown>;
    marks?: { type: string; attrs?: Record<string, unknown> }[];
    content?: DocNode[];
};

function attrStr(val: unknown, fallback = ''): string {
    if (typeof val === 'string') return val;
    if (typeof val === 'number' || typeof val === 'boolean') return String(val);
    return fallback;
}

function isSafeUrl(raw: unknown): string | null {
    if (typeof raw !== 'string') return null;
    const trimmed = raw.trim();
    if (!trimmed) return null;
    if (trimmed.startsWith('/')) return trimmed;
    try {
        const parsed = new URL(trimmed);
        if (parsed.protocol === 'http:' || parsed.protocol === 'https:' || parsed.protocol === 'mailto:') {
            return trimmed;
        }
    } catch {
        return null;
    }
    return null;
}

function renderMarks(text: string, marks: DocNode['marks']): React.ReactNode {
    if (!marks || marks.length === 0) return text;
    if (marks.some((m) => m.type === 'suggestionDelete')) {
        return null;
    }
    let node: React.ReactNode = text;
    for (const mark of marks) {
        if (mark.type === 'suggestionInsert' || mark.type === 'commentHighlight') continue;
        if (mark.type === 'bold') node = <strong>{node}</strong>;
        else if (mark.type === 'italic') node = <em>{node}</em>;
        else if (mark.type === 'strike') node = <s>{node}</s>;
        else if (mark.type === 'code') node = <code>{node}</code>;
        else if (mark.type === 'subscript') node = <sub>{node}</sub>;
        else if (mark.type === 'superscript') node = <sup>{node}</sup>;
        else if (mark.type === 'highlight') {
            const color = typeof mark.attrs?.color === 'string' ? mark.attrs.color : '#FFF0B3';
            node = (
                <mark style={{ backgroundColor: color }} className="rounded px-0.5">
                    {node}
                </mark>
            );
        } else if (mark.type === 'textStyle' && typeof mark.attrs?.color === 'string') {
            node = <span style={{ color: mark.attrs.color }}>{node}</span>;
        } else if (mark.type === 'link') {
            const safeHref = isSafeUrl(mark.attrs?.href);
            if (safeHref) {
                const external = safeHref.startsWith('http');
                node = external ? (
                    <a href={safeHref} target="_blank" rel="noopener noreferrer">
                        {node}
                    </a>
                ) : (
                    <Link href={safeHref}>{node}</Link>
                );
            }
        }
    }
    return node;
}

function PublicTabsBlock({
    node,
    renderNode,
}: {
    node: DocNode;
    renderNode: (n: DocNode, k: number) => React.ReactNode;
}) {
    const { t } = useTranslation();
    const panels = (node.content ?? []).filter((c) => c.type === 'tabPanel');
    const [activeIdx, setActiveIdx] = useState(0);
    if (panels.length === 0) return null;
    const activePanel = panels[Math.min(activeIdx, panels.length - 1)];

    return (
        <div className="tabs-block my-4 rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)]">
            <div className="flex flex-wrap gap-1 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 py-1.5">
                {panels.map((panel, idx) => (
                    <button
                        key={idx}
                        type="button"
                        onClick={() => setActiveIdx(idx)}
                        className={`cursor-pointer rounded px-2.5 py-1 text-xs font-medium ${
                            idx === activeIdx
                                ? 'bg-[var(--bg-elevated)] text-[var(--text-primary)] shadow-2xs'
                                : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                        }`}
                    >
                        {attrStr(panel.attrs?.title, t('docs.publicReader.tabFallback', { index: idx + 1 }))}
                    </button>
                ))}
            </div>
            <div className="tab-panel p-3">
                {(activePanel.content ?? []).map((child, idx) => renderNode(child, idx))}
            </div>
        </div>
    );
}

function PublicToggleBlock({
    node,
    renderNode,
}: {
    node: DocNode;
    renderNode: (n: DocNode, k: number) => React.ReactNode;
}) {
    const { t } = useTranslation();
    const [open, setOpen] = useState(Boolean(node.attrs?.open ?? true));
    const title = attrStr(node.attrs?.title);
    return (
        <div className="my-3 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] px-3 py-2">
            <button
                type="button"
                onClick={() => setOpen((v) => !v)}
                className="flex w-full cursor-pointer items-center gap-1.5 text-left text-sm font-semibold text-[var(--text-primary)]"
            >
                <ChevronDown className={`h-4 w-4 transition-transform ${open ? '' : '-rotate-90'}`} />
                <span>{title || t('docs.publicReader.toggleDetailsFallback')}</span>
            </button>
            {open && <div className="mt-2 pl-5">{(node.content ?? []).map((c, idx) => renderNode(c, idx))}</div>}
        </div>
    );
}

export function PublicDocRenderer({
    doc,
    allowedPageUrls = new Map<number, string>(),
}: {
    doc: TipTapDoc | null;
    allowedPageUrls?: Map<number, string>;
}) {
    const { t } = useTranslation();

    if (!doc || typeof doc !== 'object') return null;
    const root = doc as DocNode;
    const headingCounts = new Map<string, number>();

    const extractText = (n: DocNode): string => {
        if (n.type === 'text') return n.text ?? '';
        return (n.content ?? []).map(extractText).join('');
    };

    const renderNode = (node: DocNode, key: number): React.ReactNode => {
        const children = (node.content ?? []).map((c, idx) => renderNode(c, idx));

        switch (node.type) {
            case 'doc':
                return <>{children}</>;
            case 'text':
                return <React.Fragment key={key}>{renderMarks(node.text ?? '', node.marks)}</React.Fragment>;
            case 'hardBreak':
                return <br key={key} />;
            case 'paragraph':
                return <p key={key}>{children.length > 0 ? children : <br />}</p>;
            case 'heading': {
                const level = Math.min(6, Math.max(1, Number(node.attrs?.level ?? 1)));
                const txt = extractText(node).trim();
                const base = headingSlug(txt);
                const count = (headingCounts.get(base) ?? 0) + 1;
                headingCounts.set(base, count);
                const id = count === 1 ? base : `${base}-${count}`;
                const Tag = `h${level}` as 'h1' | 'h2' | 'h3' | 'h4' | 'h5' | 'h6';
                return (
                    <Tag key={key} id={id}>
                        {children}
                    </Tag>
                );
            }
            case 'bulletList':
                return <ul key={key}>{children}</ul>;
            case 'orderedList':
                return <ol key={key}>{children}</ol>;
            case 'listItem':
                return <li key={key}>{children}</li>;
            case 'taskList':
                return (
                    <ul key={key} data-type="taskList" className="list-none space-y-1 pl-0">
                        {children}
                    </ul>
                );
            case 'taskItem': {
                const checked = Boolean(node.attrs?.checked);
                return (
                    <li key={key} className="flex items-start gap-2">
                        <input
                            type="checkbox"
                            checked={checked}
                            readOnly
                            aria-label={t('docs.publicReader.taskItemLabel')}
                            className="mt-1 h-4 w-4 rounded border-[var(--border-default)]"
                        />
                        <div className={checked ? 'line-through opacity-70' : ''}>{children}</div>
                    </li>
                );
            }
            case 'blockquote':
                return <blockquote key={key}>{children}</blockquote>;
            case 'horizontalRule':
                return <hr key={key} />;
            case 'codeBlock': {
                const code = extractText(node);
                const filename = typeof node.attrs?.filename === 'string' ? node.attrs.filename : null;
                return (
                    <div
                        key={key}
                        className="my-3 overflow-hidden rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)]"
                    >
                        {filename && (
                            <div className="border-b border-[var(--border-subtle)] px-3 py-1 font-mono text-[11px] text-[var(--text-muted)]">
                                {filename}
                            </div>
                        )}
                        <pre className="overflow-x-auto p-3 font-mono text-xs text-[var(--text-primary)]">
                            <code>{code}</code>
                        </pre>
                    </div>
                );
            }
            case 'drawioBlock':
                return <RenderedDrawioBlock key={key} attrs={node.attrs} />;
            case 'mermaidBlock': {
                const code = typeof node.attrs?.code === 'string' ? node.attrs.code : extractText(node);
                return (
                    <pre
                        key={key}
                        className="my-3 overflow-x-auto rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-3 font-mono text-xs text-[var(--text-secondary)]"
                    >
                        {code}
                    </pre>
                );
            }
            case 'table':
                return (
                    <div key={key} className="tableWrapper my-4 overflow-x-auto">
                        <table className="w-full border-collapse border border-[var(--border-default)] text-sm">
                            <tbody>{children}</tbody>
                        </table>
                    </div>
                );
            case 'tableRow':
                return <tr key={key}>{children}</tr>;
            case 'tableHeader':
                return (
                    <th
                        key={key}
                        className="border border-[var(--border-default)] bg-[var(--bg-surface)] px-3 py-2 text-left font-semibold"
                    >
                        {children}
                    </th>
                );
            case 'tableCell':
                return (
                    <td key={key} className="border border-[var(--border-default)] px-3 py-2">
                        {children}
                    </td>
                );
            case 'image': {
                const src = isSafeUrl(node.attrs?.src);
                if (!src) return null;
                return (
                    <img
                        key={key}
                        src={src}
                        alt={typeof node.attrs?.alt === 'string' ? node.attrs.alt : ''}
                        className="my-3 max-w-full rounded-lg border border-[var(--border-subtle)]"
                    />
                );
            }
            case 'mediaEmbed': {
                const src = isSafeUrl(node.attrs?.src);
                const filename =
                    typeof node.attrs?.filename === 'string'
                        ? node.attrs.filename
                        : t('docs.publicReader.attachmentFallback');
                if (!src) return null;
                return (
                    <a
                        key={key}
                        href={src}
                        target="_blank"
                        rel="noopener noreferrer"
                        className="my-2 inline-flex items-center gap-2 rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] px-3 py-1.5 text-xs font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
                    >
                        <FileText className="h-4 w-4 text-[var(--accent-fg)]" />
                        <span>{filename}</span>
                    </a>
                );
            }
            case 'callout': {
                const tone = attrStr(node.attrs?.tone, 'info');
                const icon = attrStr(node.attrs?.icon, '💡');
                const toneClass =
                    tone === 'warning'
                        ? 'border-[var(--warning-fg)]/40 bg-[var(--warning-bg)]'
                        : tone === 'danger'
                          ? 'border-[var(--danger-fg)]/40 bg-[var(--danger-bg)]'
                          : tone === 'success'
                            ? 'border-[var(--status-done-fg)]/40 bg-[var(--status-done-bg)]'
                            : 'border-[var(--border-default)] bg-[var(--bg-surface)]';
                return (
                    <div key={key} className={`my-3 flex gap-3 rounded-lg border p-3 ${toneClass}`}>
                        <span className="shrink-0 text-base leading-relaxed">{icon}</span>
                        <div className="min-w-0 flex-1">{children}</div>
                    </div>
                );
            }
            case 'toggleBlock':
                return <PublicToggleBlock key={key} node={node} renderNode={renderNode} />;
            case 'tabsBlock':
                return <PublicTabsBlock key={key} node={node} renderNode={renderNode} />;
            case 'layoutColumns': {
                const count = Number(node.attrs?.columns ?? 2);
                return (
                    <div key={key} className="layout-columns my-4" data-columns={count}>
                        {children}
                    </div>
                );
            }
            case 'layoutColumn':
                return (
                    <div key={key} className="layout-column">
                        {children}
                    </div>
                );
            case 'statusBadge': {
                const label = attrStr(node.attrs?.label, 'STATUS');
                return (
                    <span
                        key={key}
                        className="inline-flex items-center rounded bg-[var(--bg-subtle)] px-2 py-0.5 text-xs font-semibold uppercase text-[var(--text-primary)]"
                    >
                        {label}
                    </span>
                );
            }
            case 'dateInline':
                return (
                    <span
                        key={key}
                        className="inline-flex items-center rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 font-mono text-xs text-[var(--text-secondary)]"
                    >
                        {attrStr(node.attrs?.date)}
                    </span>
                );
            case 'anchor':
                return <span key={key} id={attrStr(node.attrs?.id)} />;
            case 'mention':
                return (
                    <span
                        key={key}
                        className="rounded bg-[var(--accent-subtle)] px-1 font-medium text-[var(--accent-fg)]"
                    >
                        @{attrStr(node.attrs?.label ?? node.attrs?.id, t('docs.publicReader.userFallback'))}
                    </span>
                );
            case 'issueEmbed': {
                const issueKey = attrStr(node.attrs?.issue_key);
                return (
                    <span
                        key={key}
                        className="doc-issue-card doc-issue-card-restricted"
                        data-testid={`public-issue-embed-${issueKey}`}
                        data-restricted="true"
                    >
                        <Lock className="h-3 w-3" />
                        <span className="font-mono text-xs font-semibold">
                            {issueKey || t('docs.publicReader.issueFallback')}
                        </span>
                        <span className="text-xs">({t('docs.publicReader.restrictedIssue')})</span>
                    </span>
                );
            }
            case 'pageEmbed': {
                const targetId = Number(node.attrs?.page_id);
                const publicUrl = allowedPageUrls.get(targetId);
                if (!publicUrl) {
                    return (
                        <span
                            key={key}
                            className="inline-flex items-center gap-1 rounded border border-[var(--border-default)] bg-[var(--bg-surface)] px-2 py-0.5 text-xs text-[var(--text-muted)]"
                        >
                            <Lock className="h-3 w-3" />
                            {t('docs.publicReader.restrictedPage')}
                        </span>
                    );
                }
                return (
                    <Link key={key} href={publicUrl} className="doc-page-embed">
                        <DocPageIcon className="h-4 w-4 shrink-0" />
                        <span className="truncate font-medium">{attrStr(node.attrs?.title, t('docs.untitled'))}</span>
                    </Link>
                );
            }
            case 'excerpt':
                return node.attrs?.hidden ? null : (
                    <div key={key} className="doc-excerpt my-3 rounded border border-[var(--border-subtle)] p-3">
                        {children}
                    </div>
                );
            case 'excerptInclude':
            case 'contentByLabel':
            case 'pagePropertiesReport':
            case 'inlineTasksReport':
            case 'jqlIssuesBlock':
            case 'inlineDatabase':
            case 'syncedBlock':
                return (
                    <div
                        key={key}
                        className="my-2 inline-flex items-center gap-1.5 rounded border border-[var(--border-default)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-xs text-[var(--text-muted)]"
                    >
                        <Lock className="h-3.5 w-3.5" />
                        <span>{t('docs.publicReader.restrictedPage')}</span>
                    </div>
                );
            case 'openApiBlock': {
                const title = attrStr(node.attrs?.title);
                return (
                    <div
                        key={key}
                        className="my-2 inline-flex items-center gap-1.5 rounded border border-[var(--border-default)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-xs font-medium text-[var(--text-secondary)]"
                    >
                        <span>{title || t('docs.openapi.badge')}</span>
                    </div>
                );
            }
            case 'smartLink': {
                const href = isSafeUrl(node.attrs?.url ?? node.attrs?.href);
                const label = attrStr(node.attrs?.title ?? node.attrs?.url);
                if (!href) return <span key={key}>{label}</span>;
                return (
                    <a key={key} href={href} target="_blank" rel="noopener noreferrer" className="underline">
                        {label}
                    </a>
                );
            }
            case 'mathInline':
                return (
                    <code key={key} className="rounded bg-[var(--bg-subtle)] px-1 font-mono text-xs">
                        {attrStr(node.attrs?.latex)}
                    </code>
                );
            case 'mathBlock':
                return (
                    <pre
                        key={key}
                        className="my-3 overflow-x-auto rounded bg-[var(--bg-surface)] p-3 font-mono text-xs"
                    >
                        {attrStr(node.attrs?.latex)}
                    </pre>
                );
            case 'tocBlock':
                return null;
            default:
                return children.length > 0 ? <div key={key}>{children}</div> : null;
        }
    };

    return <div className="doc-prose">{renderNode(root, 0)}</div>;
}
