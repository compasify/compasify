# Compasify Design System (`DESIGN.md`)

Living source of truth for Compasify's UI design system, reusable component conventions, and generalized UI refinements.

> **Scope split**: Keep brand logo specs and static asset inventory in `docs/BRAND_GUIDELINES.md`, product/architecture decisions in `DECISIONS.md`, and UI tokens, component patterns, and visual/interaction refinements here.

## Maintenance Rules

- **Consult before UI work**: Read this file before building new screens or modifying existing UI. Match existing tokens, primitives, and patterns rather than introducing one-off styles.
- **Generalize UI refinements**: Whenever a UI fix or polish pass establishes a reusable rule (spacing, overflow handling, modal scrolling, form ergonomics, badge semantics, dark-mode contrast, etc.), add or refine a concise rule here automatically—no need to ask the user unless the change conflicts with an existing standard or product decision.
- **No hardcoded colors**: Use CSS custom properties (`var(--...)`) from `resources/css/app.css` so light mode, dark mode, and print styles stay in sync. Only use explicit hex values when a token does not exist (and promote recurring colors to tokens in `resources/css/app.css` + this file).
- **No stock shadcn color classes**: `text-muted-foreground`, `text-destructive`, `text-primary`, `bg-muted` and the like are not defined here and silently fall back to the body text color. A bare `border` also draws in the text color. Always name the token: `text-[var(--text-muted)]`, `border border-[var(--border-default)]`.
- **Keep it reusable**: Record generalizable rules and conventions, not one-off page-specific implementation trivia.

---

## 1. Foundations & Tokens (`resources/css/app.css`)

Compasify follows a crisp, high-contrast, Jira/Atlassian-inspired visual language built on Tailwind CSS v4 (`@import 'tailwindcss'`), CSS custom properties, and Radix UI primitives.

### Theme & Density Modes

- **Themes**: `light`, `dark`, and `system` via `useTheme()` (`resources/js/hooks/useTheme.ts`). Dark mode toggles `.dark` on `<html>` (`@custom-variant dark (&:where(.dark, .dark *))`). Every new surface, border, text, badge, chart, and editor mark must maintain Light + Dark WCAG AA contrast parity.
- **Density**: `comfortable` (default) and `compact` (`html.density-compact`) via `useDensity()` (`resources/js/hooks/useDensity.ts`). Use density tokens for dense lists, tables, and board cards:
  - `--density-row-py`: `0.625rem` (comfortable) / `0.325rem` (compact)
  - `--density-card-p`: `0.75rem` (comfortable) / `0.5rem` (compact)
  - `--density-gap`: `0.75rem` (comfortable) / `0.45rem` (compact)

### Color Tokens

| Role | CSS Variable | Light | Dark | Usage |
|---|---|---|---|---|
| Canvas | `--bg-canvas` | `#ffffff` | `#1d2125` | Page background, form input background |
| Surface | `--bg-surface` | `#f7f8f9` | `#22272b` | Sidebars, secondary panels, table headers, callouts |
| Elevated | `--bg-elevated` | `#ffffff` | `#282e33` | Cards, dialogs, sheets, popovers, dropdowns, TopNav |
| Subtle | `--bg-subtle` | `#f1f2f4` | `#2c333a` | Secondary buttons, tabs rail, pills, code blocks, skeletons |
| Hover | `--bg-hover` | `#e9ebee` | `#38414a` | Interactive row/button/menu hover fill |
| Overlay | `--bg-overlay` | `rgba(9,30,66,0.54)` | `rgba(16,18,20,0.72)` | Dialog, AlertDialog, and Sheet backdrops |
| Text Primary | `--text-primary` | `#172b4d` | `#dee4ea` | Headings, primary copy, active tab labels |
| Text Secondary | `--text-secondary` | `#44546f` | `#b6c2cf` | Supporting copy, inactive tabs, ghost button text |
| Text Muted | `--text-muted` | `#626f86` | `#8c9bab` | Metadata, placeholders, descriptions, secondary icons |
| Border Default | `--border-default` | `#dfe1e6` | `#38414a` | Standard cards, inputs, dividers, chrome |
| Border Subtle | `--border-subtle` | `#ebecf0` | `#2c333a` | Soft inner dividers, subtle containers |
| Border Strong | `--border-strong` | `#b3b9c4` | `#596773` | Hover borders, scrollbars, blockquotes |
| Accent Primary | `--accent-primary` | `#0c66e4` | `#579dff` | Primary CTA background, active indicators |
| Accent Hover | `--accent-primary-hover` | `#0055cc` | `#85b8ff` | Primary CTA hover |
| Accent Subtle | `--accent-subtle` | `#e9f2ff` | `#1c2b41` | Active nav fill, selected cells, mentions |
| Accent FG | `--accent-fg` | `#0c66e4` | `#579dff` | Links, active indicators, checkmarks |
| Focus Ring | `--focus-ring` | `#388bff` | `#579dff` | Keyboard `focus-visible` outlines/rings |

### Semantic & Workflow Status Tokens

| State | Background | Foreground |
|---|---|---|
| To Do / Neutral | `--status-todo-bg` (`#dfe1e6` / `#2c333a`) | `--status-todo-fg` (`#44546f` / `#b6c2cf`) |
| In Progress / Info | `--status-in-progress-bg` / `--info-bg` (`#e9f2ff` / `#1c2b41`) | `--status-in-progress-fg` / `--info-fg` (`#0c66e4` / `#579dff`) |
| Done / Success | `--status-done-bg` / `--success-bg` (`#dcfff1` / `#1c3329`) | `--status-done-fg` / `--success-fg` (`#1f845a` / `#4bce97`) |
| Warning | `--warning-bg` (`#fff7d6` / `#332e1b`) | `--warning-fg` (`#a54800` / `#f5cd47`) |
| Danger / Destructive | `--danger-bg` (`#ffeceb` / `#42221f`) | `--danger-fg` (`#ae2e24` / `#f87168`) |

### Typography

- **UI Sans (`--font-sans`)**: `Inter` (`400`, `500`, `600`, `700`). Body defaults to `text-sm` (`14px`); dense controls, tabs, and badges use `text-[13px]` or `text-xs` (`12px`).
- **Monospace (`--font-mono`)**: `JetBrains Mono` (`400`, `500`) — always use `font-mono` for issue keys (`ENG-42`), CQL, keyboard shortcuts (`⌘K`), IDs, webhooks/tokens, and code snippets.
- **Section Eyebrows**: `text-[11px]` (`0.6875rem`), `font-semibold`, `uppercase`, `tracking-wider` (`0.05em`), `text-[var(--text-muted)]`.

### Elevation, Radii & Motion

- **Shadows**:
  - `--shadow-sm` / `shadow-2xs`: buttons, cards, subtle controls, inline issue cards.
  - `--shadow-md`: popovers, selects, dropdowns, toasts.
  - `--shadow-lg`: dialogs, alert dialogs, sheets.
  - `--shadow-card`: Kanban / board cards.
- **Border Radii**:
  - `rounded` (`4px`): badges, inline code, small status tags.
  - `rounded-md` (`6px`): buttons, inputs, textareas, selects, tabs rail, menu items.
  - `rounded-lg` (`8px`): cards, popovers, select menus, doc blocks.
  - `rounded-xl` (`12px`): dialogs, alert dialogs, empty state panels.
- **Transitions**: Keep micro-interactions crisp (`duration-150` for buttons/overlays/popovers, `duration-200 ease-out` for sheets). Avoid bouncy or sluggish animations.

---

## 2. Layout Shells (`resources/js/layouts/`)

Always choose the matching layout shell instead of rebuilding navigation chrome:

- **`AppShell`**: Base authenticated shell.
  - Sticky `TopNav` (`h-14`, `z-30`, `bg-[var(--bg-elevated)]/95 backdrop-blur-xs`).
  - Collapsible desktop sidebar (`w-60`, `sticky top-14 h-[calc(100dvh-3.5rem)]`, `bg-[var(--bg-surface)]`, persisted in `localStorage` under `compasify.sidebar.hidden`); mobile uses a left `Sheet` (`w-72`).
  - Default content container: `max-w-6xl mx-auto min-w-0 w-full flex-1 px-4 py-6 sm:px-6`.
  - Use `fullBleed` for wide workspace views (boards, timelines, docs) and `fullBleed="viewport"` (`h-dvh overflow-hidden`) for canvas/editor surfaces that own their own scroll regions.
- **`ProjectLayout`**: Wraps project views with shared filter context, optional `ProjectTabs`, `ProjectIssuePreview`, backdrop styling, and fullscreen mode (`useProjectFullscreen()`).
  - Project tabs built around a wide data table (such as Development) use the full width (`w-full`), not a centered `max-w-*` container. Relax cell truncation at `2xl` so the extra room shows more text.
- **`ProjectSettingsLayout`**: Dedicated project settings sidebar + section routing.
- **`OrgAdminLayout`** & **`SystemSettingsLayout`**: Dedicated admin sidebars using `AdminSidebarMenu` (GitLab-style grouped submenus, default `max-w-6xl`).
- **`AuthLayout`**: Minimal centered shell for sign-in, setup, and auth flows.
- **Public home page (`pages/Home/Index.tsx`, `components/home/`)**: Show the real product, never drawn mockups. Pictures live in `resources/images/home/` and are cut from `docs/images/screenshots/`; update both when screenshots change. Large color fields use `--brand-500` and the `--home-*` tokens. Display headings need a line height of at least `1.1` so Vietnamese accents do not touch the line above.

---

## 3. Core UI Primitives (`resources/js/components/ui/`)

Always reuse primitives from `@/components/ui/*` (and `cn()` from `@/lib/utils`):

- **Buttons (`button.tsx`)**:
  - Variants: `default` (primary blue), `destructive` (`#C9372C` / hover `#AE2E24`), `outline`, `secondary`, `ghost`, `link`.
  - Sizes: `default` (`h-9 px-3.5`), `sm` (`h-8 px-2.5 text-xs`), `lg` (`h-10 px-5`), `icon` (`h-8 w-8`).
  - Includes `cursor-pointer`, `active:scale-[0.99]`, and `focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)]`. Always pass `type="button"` on non-submit buttons inside forms.
- **Form Controls (`input.tsx`, `textarea.tsx`, `select.tsx`, `combobox.tsx`, `checkbox.tsx`, `switch.tsx`, `label.tsx`)**:
  - Inputs and `SelectTrigger` share `h-9 rounded-md border-[var(--border-default)] bg-[var(--bg-canvas)] text-sm`.
  - Use `Select` / `Combobox` instead of raw unstyled `<select>` whenever possible; `SelectTrigger` truncates long labels safely (`[&>span]:min-w-0 [&>span]:truncate`).
- **Cards (`card.tsx`)**: `rounded-lg border-[var(--border-default)] bg-[var(--bg-elevated)] shadow-2xs`, with `CardHeader` (`p-5 pb-3`) and `CardContent` (`p-5 pt-2`).
- **Badges (`badge.tsx`)**: Variants `default`, `primary`, `success`, `warning`, `danger`, `outline` (`rounded px-2 py-0.5 text-xs font-semibold`).
- **Tabs (`tabs.tsx`)**: Segmented rail (`bg-[var(--bg-subtle)] p-1 rounded-md border`) with elevated active trigger (`bg-[var(--bg-elevated)] shadow-2xs`).
- **Overlays (`dialog.tsx`, `alert-dialog.tsx`, `sheet.tsx`, `popover.tsx`, `dropdown-menu.tsx`, `tooltip.tsx`, `command.tsx`)**:
  - Backdrop uses `bg-[var(--bg-overlay)] backdrop-blur-[2px] z-50`.
  - Use `AlertDialog` (never `window.confirm()`) for destructive or irreversible confirmations (`AlertDialogAction` defaults to `variant="destructive"`, `AlertDialogCancel` uses `outline`).
  - Use `Dialog` for forms/inspectors; use `Sheet` (`right` `w-96`, `left` `w-80`) for side drawers and detail panels.
- **Feedback & States (`sonner.tsx`, `skeleton.tsx`, `components/empty/EmptyState.tsx`)**:
  - Toasts via `sonner` (`bottom-right`, `richColors`, `closeButton`, synced with `effectiveTheme`). Flash `toast` -> `toast.success`, `status` -> `toast.info`.
  - Empty states: reuse `<EmptyState variant="..." />` (dashed `rounded-xl` surface with token-aware SVG illustration, title, description, and optional primary/secondary CTA).
  - Loading states: reuse `<Skeleton />` (`animate-pulse bg-[var(--bg-subtle)]/90`) or `PageSkeleton`.
  - Never stretch one bare `Skeleton` over a whole editor: it reads as a blank page. Editors that take seconds to open show a spinner with a label until the content is drawn (`DesignOpening` for designs).
- **Icons**:
  - Standard UI icons: `lucide-react` (`h-4 w-4` in buttons/nav, `h-3.5 w-3.5` in compact badges/submenus).
  - Brand & Jira-style issue/project icons: `resources/js/components/icons/JiraIcons.tsx` (`CompasifyLogo`, `IssueTypeIcon`, `ProjectAvatar`).
  - Compasify Docs: `resources/js/components/icons/DocsIcons.tsx`. `DocsIcon` marks the product, `DocPageIcon` stands in for a page without its own emoji. `DocsLineIcon` is the outline version for navigation, tabs, menus and buttons beside `lucide-react` icons. Do not use a paper emoji or `FileText` for them on new surfaces.

---

## 4. Rich Text, Docs & Collaboration (`resources/css/app.css`)

- Issue descriptions & comments use `.tiptap-prose` (compact headings, `0.45rem` block rhythm, `.tiptap-mention` pills).
- Native Docs use `.doc-prose` (`0.9375rem`, `line-height: 1.7`, generous heading rhythm with `scroll-margin-top: 4.5rem`).
- Reuse existing prose classes for callouts (`.doc-callout-*`), status badges (`.status-badge-*`), embeds (`.doc-issue-card`, `.doc-page-embed`), and collaborative suggestion marks (`.suggestion-insert`, `.suggestion-delete`) so Light, Dark, Focus Mode, and `@media print` all work automatically.
- Editor hover affordances (the block gutter's add and drag buttons) hide as soon as the user types and return only when the pointer moves over a block, so they never compete with the text being written.

---

## 5. Cross-Cutting UI Rules

- **Bilingual i18n (EN / VI)**: Never hardcode user-visible strings; add keys to both `resources/js/i18n/en.ts` and `resources/js/i18n/vi.ts`. Design layouts (buttons, tabs, table headers, badges) to tolerate longer Vietnamese labels without clipping or wrapping awkwardly.
- **Accessibility**: Keep `focus-visible` rings intact, provide `aria-label` on icon-only buttons, preserve keyboard shortcuts (`useJiraShortcuts`), and avoid `outline-none` without a visible focus replacement.
- **Print Safety**: Mark non-printable chrome/toolbars with `data-print-hidden` or `print:hidden` (`@media print` already hides `header`, `aside`, `[data-print-hidden]`, and `[data-sonner-toaster]`).

---

## 6. Transactional Email (`resources/views/vendor/laravel/mail/`)

- **One look for every email**: Views extend `laravel::mail.message` and import `laravel::mail.components`; our overrides of both (and of `layout`) also style the framework's password reset and verification emails. Keep each view to its content: `eyebrow` (optional), `title`, `byline`, `quote`, one `button`.
- **Every email fills** `preheader` (inbox preview line), `content` and `reason` (why the person got it). Use `subcopy` for fine print, with `fallback_link` on account and invitation links.
- **Logo**: The header shows `cid:compasify-mark`, which `SystemMailTransport` attaches from `public/brand/compasify-mark.png`, so it also appears when the server is not public. Never link header images to `APP_URL`, and never use SVG.
- **Colors are hex copies of the light tokens**, because mail clients do not read CSS variables. When a token changes, update `components.html` and the dark-mode classes in `layout.html`.
- **Outlook desktop sets the limits**: tables and inline styles only, `mail.spacer()` instead of table margins, column widths on every cell, and no percentage-width table outside the 600px column. Never rely on images, web fonts, or a media query for the layout to work. Two columns is the most a phone fits.
- **Text people wrote** goes through `mail.quote()` and is never marked `safe`. Check the plain text version too; `mail_text` is true while it renders.

---

## 7. Settings Pages (`resources/js/components/settings/SettingsPrimitives.tsx`)

Applies to system, organization, project and board settings, and to the Docs settings dialog. Reference pages: Git & Webhooks (`GitConnectionsTab.tsx`) for lists, Organizations & access (`GeneralSystemSettings.tsx`) for switches.

- **Shell**: The layout sets one content width (`max-w-5xl`); pages never set their own. Exactly one `h1`, drawn by `SettingsPageHeader` (icon matching the sidebar item, title, one-line subtitle, page-wide actions on the right). Pages in `SystemSettingsLayout` and `ProjectSettingsLayout` pass `title`/`subtitle` and get it for free. Space blocks with `space-y-6`.
- **Tool pages opened from a settings section** (such as Project agents and the Agent Run Console) use the same settings layout with that section active. They start with the content: no "how it works" cards, and no number tiles that repeat the tab counts.
- **Say it once**: A card never repeats the page title or subtitle. When the page has a single card, give the card no title, or a title that names its content ("Connected repositories"), with the count beside it. Explain a repeated option once in the card description, not on every row.
- **Card**: `SettingsCard` with a `text-sm` title, optional count and `text-xs` description, and one action at the top right. No icons in card titles; icons belong in row tiles. Group related settings in one card instead of one card each.
- **No boxes inside cards**: Content sits edge to edge and is separated by hairline dividers. Do not wrap a row, a switch or a sub-group in its own bordered or tinted panel. Sub-groups get a `text-xs font-semibold` caption, never uppercase.
- **Headline numbers**: Overview pages use `StatTile` (`components/admin/StatTile.tsx`); pass `href` or `onClick` when the number leads to its list.
- **Lists**: `SettingsRows` + `SettingsRow` (icon tile, name, short facts, details below, controls on the right). When rows share several controls, align them with `SettingsColumns` and one shared `lg:grid` template. Use `SettingsTable` for real tabular data (matrices, logs, many comparable columns). Switched-off rows fade with `inactive`.
- **Switches**: `SettingsToggle`, stacked directly in the card. Do not add a coloured note that only restates whether the switch is on.
- **Creating and editing**: Lists come first. "Add" is a button in the card header that opens a `Dialog`; creation forms are never permanently open above or beside the list. Exceptions: adding one value to a list being edited, and full-page builders. Row delete is a ghost trash icon that turns danger on hover, confirmed in an `AlertDialog` that names the item.
- **Forms**: `SettingsField` in `SettingsBody`, two columns from `sm` for short fields. Save lives in `SettingsSaveBar` at the bottom right of the card it saves, disabled until something changed. A setting that applies immediately has no Save button.
- **Notes**: `SettingsNote`, only for what the reader must know before acting. Tones are `neutral`, `success`, `warning`, `danger`.
- **Badges**: Only for states worth scanning (default, error, disabled, count). Never print raw enum values such as `short_text` or `owner`; translate them.
- **Empty**: `EmptyState` when the page has nothing yet, `SettingsEmpty` inside a card that stays useful.
- **Dangerous actions** go last, in a `SettingsCard danger`.

---

## 8. UI Refinements & Micro-Patterns

Add generalized refinements here whenever UI edits solve recurring layout, overflow, visual, or interaction issues:

- **Scrollable modals with sticky headers**: When a `Dialog` can grow taller than the viewport, pass its header through `DialogContent`'s `header` prop instead of nesting `DialogHeader` inside scrolling children. This keeps the header pinned (`max-h-[90dvh] flex-col overflow-clip`), scrolls only the body with `overscroll-contain scrollbar-thin scrollbar-gutter-stable`, prevents title/close-button collision (`pr-14` + `wrap-anywhere`), and hides the close button in print.
- **Overflowing tab rows**: Never show a scrollbar under tabs. Fade the overflowing edge and show floating `<` `>` buttons on hover (`TabScroller`), and keep row actions such as `+` outside the scrolling list so they stay visible.
- **Calendars**: Fit the calendar to the screen (`ProjectLayout fitViewport`) so month rows share the height left; scroll only below the minimum row height. A day that cannot show every bar folds the rest into a "+N more" line that opens the full list, and a week shows them all. Clicking or dragging over empty days creates an issue with those dates, right-clicking an issue opens the shared issue menu and right-clicking an empty day opens the day menu. Days and bars change background on hover, and hovering anywhere in a day reveals its `+` button. When weekends are hidden, say how many issues that hides.
- **Display options panels**: Build them from `ViewSettingsPanel` and its parts: `SettingsGroup` (titled block), `SettingsRow` / `SettingsSwitch` (name left, control right, one line) and `SettingsChips` (sets such as columns). Keep only what changes the display or calculation here; one-off actions (what-if, export, lists) belong in the `…` menu. Spell labels out instead of abbreviating, and keep the reset label to one word.
- **Canvases (whiteboard)**: The canvas fills its whole container edge to edge, without a page header, toolbar row, border or margin, and never scrolls the page. The page title and actions float on it at the top as cards (`PageHeader floating`); the wheel pans, Ctrl + wheel zooms. Tools float bottom center, zoom bottom right (below the page actions when the canvas is narrower than 1080px), and actions for the selection appear above it, or below when there is no room. Build the bars from `FLOATING_BAR` and `FloatingButton` (`resources/js/components/whiteboard/WhiteboardPalette.tsx`), show each shortcut in its tooltip, and keep the save state beside undo. Every whiteboard uses `WhiteboardCanvas` with `useWhiteboard`; a new place passes its own endpoint and `header` instead of copying the board. What people do together (comments, timer, voting, private mode, versions) opens from the rail at the right edge in one panel at a time (`WhiteboardPanel`), which becomes a sheet at the bottom on narrow canvases; notices everyone must see sit top center. A new element type has to be drawn in both `WhiteboardElementView` and `render.ts`, so that exports and previews match the board.
- **Design editor (Docs)**: `components/design/` fills the page below the normal `PageHeader`: panels on the left, one toolbar for the selection above the canvas (it moves to a second row when the space is narrow), pages and zoom below. Draw every element, thumbnail and sample with `DesignEngine`, never with HTML that only looks similar, so the screen, an assistant's preview and the exported file agree. Change a design only through `run(ops)`; it gives undo, saving and live updates. Settings of a selection open from `ToolPopover`; use `Choice`, `Tick`, `Segment` and `Slider` for their fields. Colors chosen by people belong to the design and are the one place hex values are allowed.
- **Interface design editor (Docs)**: `components/interface-design/` fills the page below the normal `PageHeader`: pages and layers on the left, settings of the selection on the right, tools floating at the bottom center. Both side panels can be hidden and start hidden on phones. Call engine logic with `useEngine`, and wrap a component that reads engine state in `observed`; never render a Vue component. Build settings from `fields.tsx` (`Section`, `NumberField`, `Choose`, `IconChoice`) and `PaintSwatch`. Name engine commands by id in `interface.command`, so they are translated. Colors chosen by people belong to the design and may be hex values. Public pages lack `AppShell`, so wrap shared editors shown there in their own `TooltipProvider`.
- **Thumbnail cards (designs)**: Lists of designs use `DesignThumbnail`: the picture on `--bg-subtle`, then name and size; the whole card is one link, and icon actions sit on the picture, shown on hover, focus or touch. Grids use `repeat(auto-fill, minmax(13rem, 1fr))`.
- **Say "project", never "space"**: Name a place with `docsProjectName`, which gives "General" for pages outside any project.
- **Data tables (Docs)**: Call it "Data table" / "Bảng dữ liệu", never "database". An empty one offers templates. Everything is edited where it is shown: a column from its heading, a view from its tab, a cell in place, and people and issues are picked by searching, never by typing an id. A table page uses the page's own title and starts at full width until someone picks a page width. Rows are numbered; the number turns into a checkbox on hover, and ticked rows get one floating action bar. A column's heading, its hover handle and right-click all open the same menu. Ask before anything that loses values.
- **Presentations (Docs)**: A presentation is the design editor with `isSlides`: the list of slides on the left, one slide on the canvas, speaker notes below. Put what only slides need behind that flag and share the rest; do not copy the editor. The main action is Present. New slides take their fonts, colors and background from the deck (`lib/design/slides.ts`).
- **File actions of a page**: A page type that is a file (spreadsheet, presentation) gives its import and export to the page's `⋯` menu through `onFileActions`; do not add a row or a second menu for them.
- **Spreadsheets (Docs)**: The grid fills the page under the page header and scrolls by itself. Import and export are in the page's `⋯` menu, and a row above the grid appears only for a save that failed or a newer version; everything about cells stays in the editor's own toolbar, kept to one row with the rest behind `⋮`. The editor paints on a canvas and cannot read CSS variables, so `lib/spreadsheet/theme.ts` repeats the colors of `app.css`: change both together. An import over existing content asks first, and says afterwards which parts of the file were left out.
- **Timelines**: Fit the chart to the screen (`ProjectLayout fitViewport`) with one scroll area, and keep Today and the scale in the toolbar, never floating over rows. Only draw a bar for real dates: an undated row stays empty and offers "Set dates" on hover, and an undated parent shows a thin span of its children. Red marks the critical path only. Row tools (explain, "…") and bar handles appear on hover or focus.
- **Choosing people**: Never list people in a plain `Select` or menu; an organization can have hundreds. Use `components/people/PersonSelect.tsx`: `PersonSelect` for one person in a form, `PersonMultiSelect` for several, `PersonMenu` behind a button of your own and `PersonList` inside a menu. Search ignores Vietnamese marks and also matches the email. Adding people to a project always opens `AddProjectMembersDialog`.
- **Issue menus**: Every list, board or table of issues opens the same menu, through `useIssueActionMenu` (`components/issues/`): right-click, Shift+F10 and the "…" button (`IssueMenuButton`) show the same commands in the same order, and a surface only adds what belongs to it (cell commands in the List, sprints in the Backlog). Hide what the person may not do, disable moves that lead nowhere, and keep the browser menu inside text fields.
- **Flex & grid overflow safety**: Always put `min-w-0` on flex/grid containers holding truncated text, inputs, code blocks, or tables (`truncate`, `overflow-x-auto`) so long keys, URLs, or Vietnamese strings never blow out horizontal layouts.
- **Copyable values & snippets**: Show keys, commands and config with `CopyableText` (`components/ui/copyable-text.tsx`): the icon-only copy button sits inside the frame at the top right and turns into a check once copied. Never put a separate copy button beside the frame.
- **Long personal settings pages**: Split them into a few `Tabs` kept in `?tab=`, put the person's own details first, and collapse long lists (such as sessions) to the first 5 rows with a "show all" button.
- **Interactive affordance**: All clickable custom elements (buttons, tabs, triggers, dropdown items, close icons) must have `cursor-pointer` and clear hover + `focus-visible` states; disabled elements use `disabled:pointer-events-none disabled:opacity-50`.
- **Confirmation footers**: Place cancel and primary/destructive actions in `flex-col-reverse gap-2 sm:flex-row sm:justify-end` so the primary action sits on the right on desktop and on top on mobile.
- **Reports & charts**: Build report pages from `resources/js/components/reports/ReportPage.tsx` (title, filters, export, `StatTile` numbers, chart, table, one line on how to read it) and list them in `reportCatalog.ts`. Take chart colors and axes from `components/charts/chartPalette.ts`, never hex values in a page: blue is created or in progress, green is done, orange is scope or an average, grey is to do or a plan. Groups without a meaning of their own take `palette.series` in order (five at most, the rest is neutral), and the split must also be readable in the table. One y-axis per chart; two measures get two charts. HTML bars use the matching `--chart-*` tokens. Every chart has a table or CSV with the same numbers, and a number that has a list links to it.
- **Long card columns**: Never draw every card of a board column at once. Use `useCardBatches` + `NextCardBatch`, or `BatchedCards` (`resources/js/components/boards/cardBatches.tsx`): 50 cards per column, 10 per swimlane cell, more as the end scrolls near. Counts, filters and drop positions still use the full list. Boards fill the height left on the screen (`ProjectLayout fitViewport`) inside `BoardScrollArea`: each column scrolls by itself between its fixed name and create button, the sideways scrollbar stays in view, and a minimap appears when the columns are wider than the screen. A board with swimlanes scrolls as one, with the column names sticky.
- **Lazy-loaded global modals**: Mount heavy global modals (`GlobalCreateModal`, `QuickSearchModal`, `KeyboardShortcutsModal`) lazily inside `<Suspense fallback={null}>` only when open to keep initial shell renders fast.
- **Project tab filter toolbars & counter contrast**: Reserve `Button variant="default"` (solid `--accent-primary`) for primary CTAs—never for active filter toggles (and never nest `Badge variant="outline"` inside a solid primary button). For segmented type/category filters in project views, use a `bg-[var(--bg-subtle)]` tabs rail with elevated active triggers (`bg-[var(--bg-elevated)] text-[var(--text-primary)] shadow-2xs`) and high-contrast counter pills (`bg-[var(--accent-subtle)] text-[var(--accent-fg)]` when active), pair with a clearable `h-8` search input (no separate Submit button), and hide the filter toolbar when the dataset is empty and no filters are active. Keep the toolbar on one row at 1280px: filters on the left, view actions on the right, quick filters in one dropdown (`collapseQuickFilters`), panels, menus and the version filter as icon buttons (`components/boards/ToolbarToggle.tsx`, accent while active, showing the chosen value), rarely changed display options in the view settings panel, and never two controls for the same filter.
- **Project-scoped sub-workspaces & secondary sidebars**: Wrap project-scoped split-pane views (such as Docs) in `ProjectLayout` with `tabs`, `wide`, `fitViewport`, and `flush` so `ProjectTabs` matches Issues/Board seamlessly without extra outer padding. Use viewport-bounded flex scrolling (`min-h-0 flex-1 overflow-y-auto scrollbar-thin`) for secondary sidebars and document/content panes instead of hardcoded `top-14` sticky offsets, keep secondary sidebar headers compact (space title/switcher + clearable `h-8` search + segmented filter rail + eyebrow section header with inline controls), match `AppNavigation` row rhythm (`py-1.5 text-[13px]`), and place secondary utility links in the sidebar footer. In `PageHeader`-style sub-headers, use `h-12 shrink-0 border-b border-[var(--border-default)] bg-[var(--bg-elevated)]/95` with a subtle vertical divider separating status/presence from actions. Document editors dock their formatting toolbar full-width directly beneath `PageHeader` (`border-b border-[var(--border-default)] bg-[var(--bg-elevated)]`, single-row left-aligned with horizontal overflow and Pin/Unpin persisted in `compasify.docs.toolbarPinned`) instead of floating inside the page canvas.
- **Sidebar card headers**: Actions in the header of a narrow sidebar card are icon-only `size-6` ghost buttons with a `title` and matching `aria-label`, inside a `shrink-0` group; the card title gets `min-w-0` + `truncate`, so long Vietnamese labels never wrap or overflow the card.
- **Floating selection toolbars**: Every action is an icon-only `h-7 w-7` button with a `Tooltip` and matching `aria-label` (no inline text labels), so the bar stays compact over the selected text.
- **Progressive disclosure in headers & toolbars**: Keep page headers and index toolbars focused—at most 1 primary CTA plus 1 secondary button or essential icon toggles visible upfront, grouping view modes, utilities, and admin actions into a `More (...)` menu (show workflow/approval/CR status pills on the header only when active or non-empty). In rich-text editor toolbars, collapse headings into a single Text Style dropdown, infrequent inline marks (strikethrough, code, sub/superscript) into a More Formatting menu, and secondary blocks/macros into a rich searchable `+` Insert popover (`EditorInsertMenu`: search input with `↵ Enter` pill, 36×36 bordered icon tiles, title + description, right-aligned shortcut badges, and `View more` toggle) so only core daily actions stay visible.
- **AI output**: Show the answer, then cited sources, then merely related pages under their own heading; say so when nothing is cited. Editing actions produce suggestion marks. Warnings about outdated content use the warning tokens and always offer a way to dismiss.
- **Editor commands**: Every insertable block is defined once (`resources/js/components/editor/blockCatalog.ts`) and feeds both `/` and `+`; search matches Vietnamese and English without diacritics and leads with recently used blocks. The editor toolbar keeps everyday actions one click away on a single desktop row (undo/redo, text style, bold/italic/underline, colors, lists, link, image, table, `+`, overflow for history and pin); rarely used blocks go in the catalog, not the row.
- **One create entry per surface**: An index page has a single `Create` dropdown; do not repeat navigation the sidebar already offers. The global header `Create` dialog has Work item, Document and Project tabs and opens on Document while reading Docs.
- **Phones (`max-sm`)**: Page headers keep back, save state, the primary action and `More`; touch targets are at least 44px; the editing toolbar docks above the on-screen keyboard. Never hide the save state.
- **Builders in a dialog**: A builder with several concerns (forms) is a fixed-height `max-w-5xl` `Dialog` with a tabs rail in the header (content / settings / preview) and pinned Cancel and Save. Items are collapsed rows that open one at a time, with an add list on the right. Mount it only while open and read the record once, so a page reload never overwrites the draft; ask before discarding changes; a failed save opens the tab and item at fault. Records and their results (forms / responses) are tabs of one page, never stacked.
- **Chat**: Build it from `resources/js/components/chat/`. One `SidePanel` at a time (thread, details, pins or search) sits beside the conversation from `xl` and covers it below. Messages are drawn by `MessageBody`, never by an editor each. The list stays at the newest message unless the person scrolled up; then offer `Jump to latest` instead of moving it.
- **Review & approval surfaces**: Build them from `resources/js/components/approvals/` (steps, history, decision form, reviewer picker). Offer only actions the server says it will accept (`can_*` flags, eligible-reviewer search). A reviewer's own answer and an administrator's answer in their place never share buttons, and the latter is confirmed and labelled. What someone is deciding on never refreshes underneath them; a stale decision is refused and the new version announced. Show what was recorded when the item was sent, and warn when the item has changed since. Before sending, list every step with its people and rule (`ApproverPreview`); a step that finds nobody says why in words and is filled in place, never in a separate dialog. Choosing who approves (`FlowPicker`) starts from ready-made choices with one sentence each; `Custom` comes last and opens a plain ordered step list that asks only who approves and how many. No diagrams or conditions. Passing a review on is secondary: it sits in the `…` menu beside the answer buttons, and is a button of its own only when there is nothing to answer yet. A step names who a review came from. Being late is a warning label, never an outcome. Controls repeated in every step carry the step number in their accessible name. Show server refusals in the reader's language (`refusals.ts`).
- **Docs multi-type creation & View-first/Edit header CTA**: In the Docs sidebar, expose `+ Create` as a typed dropdown (`Page`, `Data table`, `Smart Link`, `Folder`, `Blog post`) using shared `PageTypeIcon` indicators consistently across the tree, Overview cards, and Folder grids. On editable non-folder pages, keep the editor mode switcher (`Editing` / `Suggesting` / `Viewing`) inside `PageHeader` rather than floating in the document body: show `Edit` (`E`, with split chevron when suggestions are allowed) in View mode, or the `Update` split button + compact mode dropdown in Edit/Suggest mode, and render `Share` as an icon-only button with tooltip alongside the remaining utility icons (`Star`, `Watch`, `More`). Place Labels + inline `Add a comment` in a clean footer row beneath the page content (`PageFooterBar`), and place `TOC`, `Details`, `Comments`, and `AI Assistant` in a floating vertical pill at the bottom-right of the document area (`PageFloatingControls`, with mobile fallback entries in `More (...)`). Docs pages default to full-width (`page_width: 'max'`, `page.view_props?.full_width !== false`), with a full-bleed cover banner, hover-over-title controls in Edit mode (alignment, emoji/remove emoji, status, cover, compact density `A↓`, width `Narrow` / `Wide` / `Max`), and a single-line byline (`owner`, status pill, analytics link, updated date, reading time) directly below the title.
