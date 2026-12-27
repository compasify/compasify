import type { Editor } from '@tiptap/react';
import {
    Anchor as AnchorIcon,
    AtSign,
    BookOpenCheck,
    CalendarDays,
    CheckSquare,
    ChevronsDownUp,
    CircleDot,
    Code2,
    Columns2,
    Columns3,
    Database,
    FileCode2,
    FilePlus2,
    GitBranch,
    Heading1,
    Heading2,
    Heading3,
    ImagePlus,
    Lightbulb,
    List,
    ListFilter,
    ListOrdered,
    ListTree,
    type LucideIcon,
    Minus,
    PanelTop,
    Paperclip,
    Quote,
    RefreshCw,
    Sigma,
    Table as TableIcon,
    TableProperties,
    Tag,
    Tags,
    Workflow,
} from 'lucide-react';
import type { TranslationKey } from '@/i18n';
import type { EditorInsertCategory } from './EditorInsertMenu';
import { CALLOUT_DEFAULT_ICONS } from './extensions/CalloutNode';
import { todayIsoDate } from './extensions/DateInlineNode';

/** Actions that need the surrounding editor's file inputs, dialogs or document. */
export interface BlockActions {
    pickImage: () => void;
    pickFile: () => void;
    pickPage: () => void;
    insertFootnote: (editor: Editor) => void;
}

export interface BlockCommand {
    id: string;
    titleKey: TranslationKey;
    descriptionKey: TranslationKey;
    icon: LucideIcon;
    iconTileClass?: string;
    category: EditorInsertCategory;
    keywords: string[];
    shortcut?: string;
    testId?: string;
    run: (editor: Editor) => void;
}

type Node = Record<string, unknown>;

const paragraph = [{ type: 'paragraph' }];
const columns = (count: number): Node => ({
    type: 'layoutColumns',
    attrs: { columns: count },
    content: Array.from({ length: count }, () => ({ type: 'layoutColumn', content: paragraph })),
});
const insert = (content: Node | Node[] | string) => (editor: Editor) => {
    editor.chain().focus().insertContent(content).run();
};

function newSyncGroupId(): string {
    return typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function'
        ? `sb-${crypto.randomUUID().slice(0, 12)}`
        : `sb-${Date.now().toString(36)}`;
}

/** The one list behind both the "/" menu and the "+" menu, in the order both show it. */
export function blockCommands(actions: BlockActions): BlockCommand[] {
    const block = (
        id: string,
        category: EditorInsertCategory,
        icon: LucideIcon,
        titleKey: TranslationKey,
        descriptionKey: TranslationKey,
        keywords: string[],
        run: (editor: Editor) => void,
        extra: Partial<BlockCommand> = {},
    ): BlockCommand => ({ id, category, icon, titleKey, descriptionKey, keywords, run, ...extra });
    const heading = (level: 1 | 2 | 3) => (editor: Editor) => {
        editor.chain().focus().setHeading({ level }).run();
    };

    return [
        block(
            'heading1',
            'formatting',
            Heading1,
            'ui.cmdHeading1',
            'ui.cmdHeading1Desc',
            ['h1', 'title', 'tieu de'],
            heading(1),
            { shortcut: '#' },
        ),
        block(
            'heading2',
            'formatting',
            Heading2,
            'ui.cmdHeading2',
            'ui.cmdHeading2Desc',
            ['h2', 'tieu de'],
            heading(2),
            { shortcut: '##' },
        ),
        block(
            'heading3',
            'formatting',
            Heading3,
            'docs.editor.cmdHeading3',
            'docs.editor.cmdHeading3Desc',
            ['h3', 'tieu de'],
            heading(3),
            { shortcut: '###' },
        ),
        block(
            'bulletList',
            'formatting',
            List,
            'ui.cmdBulletList',
            'ui.cmdBulletListDesc',
            ['bullet', 'ul', 'danh sach'],
            (e) => void e.chain().focus().toggleBulletList().run(),
            { shortcut: '-' },
        ),
        block(
            'orderedList',
            'formatting',
            ListOrdered,
            'ui.cmdOrderedList',
            'docs.editor.cmdOrderedListDesc',
            ['numbered', 'ol', 'danh sach so'],
            (e) => void e.chain().focus().toggleOrderedList().run(),
            { shortcut: '1.' },
        ),
        block(
            'checklist',
            'formatting',
            CheckSquare,
            'ui.cmdChecklist',
            'ui.cmdChecklistDesc',
            ['todo', 'task', 'checkbox', 'viec can lam'],
            (e) => void e.chain().focus().toggleTaskList().run(),
            { shortcut: '[]' },
        ),
        block(
            'table',
            'content',
            TableIcon,
            'ui.cmdTable',
            'ui.cmdTableDesc',
            ['table', 'grid', 'bang'],
            (e) => void e.chain().focus().insertTable({ rows: 3, cols: 3, withHeaderRow: true }).run(),
        ),
        block(
            'image',
            'media',
            ImagePlus,
            'ui.cmdUploadImage',
            'docs.editor.cmdImageDesc',
            ['image', 'photo', 'picture', 'anh', 'hinh'],
            actions.pickImage,
        ),
        block(
            'file',
            'media',
            Paperclip,
            'docs.editor.cmdFile',
            'docs.editor.cmdFileDesc',
            ['file', 'upload', 'attachment', 'video', 'pdf', 'tep'],
            actions.pickFile,
        ),
        block(
            'callout',
            'formatting',
            Lightbulb,
            'docs.editor.cmdCallout',
            'docs.editor.cmdCalloutDesc',
            ['info', 'panel', 'note', 'warning', 'ghi chu', 'canh bao'],
            insert({ type: 'callout', attrs: { tone: 'info', icon: CALLOUT_DEFAULT_ICONS.info }, content: paragraph }),
            { iconTileClass: 'text-[var(--info-fg)]', testId: 'toolbar-callout' },
        ),
        block(
            'codeBlock',
            'development',
            Code2,
            'ui.cmdCodeBlock',
            'ui.cmdCodeBlockDesc',
            ['code', 'snippet', 'ma nguon'],
            (e) => void e.chain().focus().toggleCodeBlock().run(),
            { shortcut: '```' },
        ),
        block(
            'blockquote',
            'formatting',
            Quote,
            'ui.cmdBlockquote',
            'ui.cmdBlockquoteDesc',
            ['quote', 'citation', 'trich dan'],
            (e) => void e.chain().focus().toggleBlockquote().run(),
            { shortcut: '>' },
        ),
        block(
            'toggle',
            'formatting',
            ChevronsDownUp,
            'docs.editor.cmdToggle',
            'docs.editor.cmdToggleDesc',
            ['expand', 'collapse', 'accordion', 'thu gon'],
            insert({ type: 'toggleBlock', attrs: { title: '', open: true }, content: paragraph }),
            { testId: 'toolbar-toggle' },
        ),
        block(
            'divider',
            'formatting',
            Minus,
            'ui.cmdDivider',
            'ui.cmdDividerDesc',
            ['divider', 'hr', 'line', 'duong ke'],
            (e) => void e.chain().focus().setHorizontalRule().run(),
            { shortcut: '---' },
        ),
        block(
            'issue',
            'navigation',
            CircleDot,
            'docs.editor.cmdIssue',
            'docs.editor.cmdIssueDesc',
            ['issue', 'task', 'ticket', 'cong viec'],
            insert('#'),
            { shortcut: '#' },
        ),
        block(
            'pageEmbed',
            'navigation',
            FilePlus2,
            'docs.editor.cmdPage',
            'docs.editor.cmdPageDesc',
            ['page', 'link', 'embed', 'doc', 'trang'],
            actions.pickPage,
        ),
        block(
            'mention',
            'navigation',
            AtSign,
            'docs.editor.mention',
            'docs.editor.mentionDesc',
            ['mention', 'user', 'nguoi'],
            insert('@'),
            { shortcut: '@', testId: 'toolbar-mention' },
        ),
        block(
            'date',
            'formatting',
            CalendarDays,
            'docs.editor.cmdDate',
            'docs.editor.cmdDateDesc',
            ['date', 'calendar', 'today', 'ngay'],
            (e) =>
                insert([
                    { type: 'dateInline', attrs: { date: todayIsoDate() } },
                    { type: 'text', text: ' ' },
                ])(e),
            { shortcut: '//' },
        ),
        block(
            'statusBadge',
            'formatting',
            Tag,
            'docs.editor.cmdStatusBadge',
            'docs.editor.cmdStatusBadgeDesc',
            ['status', 'badge', 'trang thai', 'nhan'],
            insert({ type: 'statusBadge', attrs: { label: 'In Progress', color: 'blue' } }),
            { iconTileClass: 'text-[var(--status-done-fg)]', testId: 'toolbar-status-badge' },
        ),
        block(
            'columns2',
            'formatting',
            Columns2,
            'docs.editor.cmdColumns2',
            'docs.editor.cmdColumns2Desc',
            ['columns', 'layout', 'chia cot'],
            insert(columns(2)),
            { testId: 'toolbar-layout' },
        ),
        block(
            'columns3',
            'formatting',
            Columns3,
            'docs.editor.cmdColumns3',
            'docs.editor.cmdColumns3Desc',
            ['columns', 'layout', 'chia cot'],
            insert(columns(3)),
        ),
        block(
            'tabs',
            'formatting',
            PanelTop,
            'docs.editor.cmdTabs',
            'docs.editor.cmdTabsDesc',
            ['tabs', 'the'],
            insert({
                type: 'tabsBlock',
                attrs: { active_tab: 0 },
                content: ['Tab 1', 'Tab 2'].map((title) => ({
                    type: 'tabPanel',
                    attrs: { title },
                    content: paragraph,
                })),
            }),
            { testId: 'toolbar-tabs' },
        ),
        block(
            'toc',
            'navigation',
            ListTree,
            'docs.editor.cmdToc',
            'docs.editor.cmdTocDesc',
            ['toc', 'table of contents', 'outline', 'muc luc'],
            insert({ type: 'tocBlock' }),
            { testId: 'toolbar-toc' },
        ),
        block(
            'inlineDatabase',
            'content',
            Database,
            'docs.editor.cmdInlineDatabase',
            'docs.editor.cmdInlineDatabaseDesc',
            ['database', 'table', 'board', 'co so du lieu'],
            insert({ type: 'inlineDatabase', attrs: { database_id: null, view_id: null } }),
            { testId: 'toolbar-inline-database' },
        ),
        block(
            'cqlIssues',
            'reporting',
            ListFilter,
            'docs.editor.cmdCqlIssues',
            'docs.editor.cmdCqlIssuesDesc',
            ['jira', 'cql', 'issues', 'work items', 'kanban'],
            insert({ type: 'cqlIssuesBlock', attrs: { cql: '', view_mode: 'table', limit: 20 } }),
            { iconTileClass: 'text-[var(--accent-fg)]', testId: 'toolbar-cql-issues' },
        ),
        block(
            'mermaid',
            'development',
            GitBranch,
            'docs.editor.cmdMermaid',
            'docs.editor.cmdMermaidDesc',
            ['diagram', 'chart', 'flowchart', 'so do'],
            insert({ type: 'mermaidBlock', attrs: { code: '', view_mode: 'split' } }),
            {
                iconTileClass: 'border-[var(--accent-primary)]/30 bg-[var(--accent-subtle)] text-[var(--accent-fg)]',
                testId: 'toolbar-mermaid',
            },
        ),
        block(
            'drawio',
            'development',
            Workflow,
            'docs.editor.cmdDrawio',
            'docs.editor.cmdDrawioDesc',
            ['drawio', 'draw.io', 'diagram', 'so do'],
            insert({ type: 'drawioBlock', attrs: { title: '', xml: '' } }),
            { iconTileClass: 'text-[var(--accent-fg)]', testId: 'toolbar-drawio' },
        ),
        block(
            'mathBlock',
            'development',
            Sigma,
            'docs.editor.cmdMathBlock',
            'docs.editor.cmdMathBlockDesc',
            ['math', 'latex', 'equation', 'formula', 'cong thuc'],
            insert({ type: 'mathBlock', attrs: { latex: '' } }),
            { testId: 'toolbar-math-block' },
        ),
        block(
            'openApi',
            'development',
            FileCode2,
            'docs.editor.cmdOpenApi',
            'docs.editor.cmdOpenApiDesc',
            ['openapi', 'swagger', 'api', 'yaml', 'json'],
            insert({ type: 'openApiBlock', attrs: { source_type: 'inline', spec_text: '' } }),
        ),
        block(
            'footnote',
            'content',
            BookOpenCheck,
            'docs.editor.footnoteLabel',
            'docs.editor.insertFootnoteDesc',
            ['footnote', 'note', 'reference', 'chu thich'],
            actions.insertFootnote,
        ),
        block(
            'anchor',
            'navigation',
            AnchorIcon,
            'docs.editor.cmdAnchor',
            'docs.editor.cmdAnchorDesc',
            ['anchor', 'link', 'jump', 'neo'],
            insert([
                { type: 'anchor', attrs: { id: 'section' } },
                { type: 'text', text: ' ' },
            ]),
        ),
        block(
            'syncedBlock',
            'content',
            RefreshCw,
            'docs.editor.cmdSyncedBlock',
            'docs.editor.cmdSyncedBlockDesc',
            ['synced', 'sync', 'reuse', 'dong bo'],
            (e) => insert({ type: 'syncedBlock', attrs: { sync_group_id: newSyncGroupId() }, content: paragraph })(e),
        ),
        block(
            'excerpt',
            'content',
            BookOpenCheck,
            'docs.editor.cmdExcerpt',
            'docs.editor.cmdExcerptDesc',
            ['excerpt', 'snippet', 'reuse', 'trich doan'],
            insert({ type: 'excerpt', attrs: { name: null, hidden: false }, content: paragraph }),
        ),
        block(
            'excerptInclude',
            'content',
            FilePlus2,
            'docs.editor.cmdExcerptInclude',
            'docs.editor.cmdExcerptIncludeDesc',
            ['excerpt', 'include', 'embed', 'trich doan'],
            insert({ type: 'excerptInclude', attrs: { page_id: null, excerpt_name: null, show_panel: true } }),
        ),
        block(
            'contentByLabel',
            'reporting',
            Tags,
            'docs.editor.cmdContentByLabel',
            'docs.editor.cmdContentByLabelDesc',
            ['label', 'list', 'macro', 'nhan'],
            insert({ type: 'contentByLabel', attrs: { labels: [], scope: 'space', limit: 20, show_excerpt: false } }),
        ),
        block(
            'pagePropertiesReport',
            'reporting',
            TableProperties,
            'docs.editor.cmdPagePropertiesReport',
            'docs.editor.cmdPagePropertiesReportDesc',
            ['properties', 'report', 'macro', 'thuoc tinh'],
            insert({ type: 'pagePropertiesReport', attrs: { labels: [], columns: [], limit: 20 } }),
        ),
        block(
            'inlineTasksReport',
            'reporting',
            CheckSquare,
            'docs.editor.cmdInlineTasksReport',
            'docs.editor.cmdInlineTasksReportDesc',
            ['tasks', 'action items', 'report', 'viec'],
            insert({ type: 'inlineTasksReport', attrs: { scope: 'space', status: 'pending', limit: 50 } }),
        ),
    ];
}
