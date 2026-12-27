<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="public/brand/compasify-logo-dark.svg">
    <img src="public/brand/compasify-logo.svg" width="320" alt="Compasify">
  </picture>
</p>

<p align="center"><strong>English</strong> · <a href="README.vi.md">Tiếng Việt</a></p>

<h3 align="center">Your issues, docs and AI agents. One workspace. Your server.</h3>

<p align="center">
  An open-source, self-hosted home for planning, writing and shipping together.<br>
  Built in Rust, licensed under MIT.
</p>

<p align="center">
  <a href="LICENSE.md"><img src="https://img.shields.io/badge/license-MIT-0C66E4" alt="MIT license"></a>
  <a href="https://github.com/compasify/compasify/actions/workflows/ci.yml"><img src="https://github.com/compasify/compasify/actions/workflows/ci.yml/badge.svg" alt="CI status"></a>
  <img src="https://img.shields.io/badge/Rust-1.99%2B-orange?logo=rust" alt="Rust 1.99 or newer">
  <img src="https://img.shields.io/badge/React-19-61DAFB?logo=react&logoColor=black" alt="React 19">
  <a href="CONTRIBUTING.md"><img src="https://img.shields.io/badge/PRs-welcome-2ea44f" alt="Pull requests welcome"></a>
</p>

<p align="center">
  <a href="#try-it-with-docker">Try it</a> ·
  <a href="#what-you-get">Features</a> ·
  <a href="#where-the-project-stands">Status</a> ·
  <a href="docs/ARCHITECTURE.md">Architecture</a> ·
  <a href="#build-it-with-us">Contribute</a>
</p>

<p align="center">
  <img src="docs/images/all-in-one.svg" width="100%" alt="Jira, Confluence, Notion, Canva, Figma, Slack, Word, Excel and PowerPoint, all connected to Compasify">
</p>

---

The plan lives in one tool. The spec lives in another. The schedule is a file on someone's laptop, and your AI assistant can't see any of it.

**Compasify puts them in the same place.** Turn a sentence in a spec into an issue. Drag that issue across a board. See it on a Gantt chart. Then let your AI assistant pick it up over MCP, using a key you control.

## Why you might like it

- **AI agents can do real work here.** The built-in [MCP](https://modelcontextprotocol.io) server gives assistants more than 100 tools for issues, sprints and docs. You choose the tools for each key, and every call follows the same permission rules as the REST API.
- **Docs and issues know about each other.** Embed live issues in a page, turn selected text into an issue, and see every page that mentions it.
- **Search has its own language, and it's quick.** Write precise searches in CQL, the Compasify Query Language. Our test suite searches 10,000 issues and fails if a benchmark query can't finish in 50 ms.
- **It opens real project files.** Read Microsoft Project `.mpp` and Primavera P6 schedules, with critical path, baselines, earned value and Monte Carlo forecasts.
- **It's yours.** The code is MIT licensed, your data stays in your PostgreSQL, and AI is optional. Use OpenAI, Anthropic, Ollama, vLLM or any compatible endpoint.

## What you get

### The tools you know, in one place

| If you know | In Compasify you get |
| :--- | :--- |
| **Jira** | Scrum and Kanban boards, backlog, sprints, epics, sub-tasks and releases<br>Custom workflows, fields and screens<br>CQL search, saved filters and dashboards<br>Burndown, velocity, cumulative flow, control chart and more reports<br>Time tracking and weekly timesheets |
| **Confluence** | Page trees for each project, written together in real time<br>Comments, suggestions, change requests and version history<br>Approvals with several steps, and approval before publishing<br>Page permissions, public links and guests<br>Import from Confluence, Markdown, HTML and Word |
| **Notion** | Data tables with typed columns, filters and sorting, shown as a list, board or calendar<br>Relations, rollups and formulas<br>Slash commands, synced blocks, callouts, toggles and columns<br>Live issues inside any page |
| **Canva** | Posters, flyers, cards, certificates and social media pictures<br>Photos, icons, charts, tables, QR codes and freehand drawing<br>A brand kit with your colors, fonts and logos<br>Pages made or changed by AI from your description |
| **Figma** | An editor for web and app screens that opens and saves `.fig` files |
| **Slack** | Channels, direct messages, threads and files, connected to issues, pages and projects |
| **Word** | Rich text pages with tables, footnotes, math, code and diagrams<br>Import from `.docx`; export to Word, PDF, HTML and Markdown |
| **Excel** | Spreadsheets with formulas, formatting and several sheets<br>Import and export of Excel and CSV files |
| **PowerPoint** | Slides with layouts, charts, speaker notes and a presenter view<br>Import and export of PowerPoint files that stay editable |

Compasify covers the everyday parts of these tools, not every feature. For example, one person at a time edits a spreadsheet, and Excel macros and charts are left out on import.

### And what connects them

| Area | Details |
| :--- | :--- |
| **Planning** | Timeline with dependencies, critical path and baselines; calendar; table view with formula columns; plans across projects; Microsoft Project, Primavera P6 and PDF schedules; earned value and risk forecasts |
| **Whiteboards** | Sticky notes, shapes, connectors, drawing, comments and voting; place issues on the board or turn notes into issues |
| **AI assistant** | Draft issues, improve or translate text, turn a transcript into meeting notes, and ask questions about your docs with cited sources |
| **AI agents** | Connect Claude Code, Cursor, Codex or VS Code over MCP, or give an agent its own account and approve its work |
| **Automation** | Visual rules that run on events, on a schedule or from a button on an issue |
| **Developer tools** | GitHub and GitLab links with automatic status changes, REST API with an OpenAPI description, webhooks and a command-line tool |
| **Chat and email** | Project news in Slack, Microsoft Teams, Mattermost or Discord; issues created from chat or email |
| **Administration** | Organizations, permission schemes, issue security, LDAP and Active Directory, OpenID Connect, two-factor sign-in and audit log |

The interface is available in English and Vietnamese, in light and dark themes.

## Try it with Docker

You need Docker with Compose 2.24 or newer, and OpenSSL. In a fresh clone:

```bash
git clone https://github.com/compasify/compasify.git
cd compasify

cat > .env <<EOF
APP_KEY=base64:$(openssl rand -base64 32)
POSTGRES_PASSWORD=$(openssl rand -hex 32)
REVERB_APP_SECRET=$(openssl rand -hex 32)
APP_URL=http://localhost:8000
REVERB_PUBLIC_PORT=8080
EOF

docker compose up -d --build --wait
```

Open <http://localhost:8000> and follow the setup page. The first person to complete it becomes the administrator.

The first build compiles the whole Rust workspace, so give it some time. On Windows, run these commands in Git Bash or WSL.

Setting it up for a team? Follow the [self-hosting guide](docs/self-hosting.md) for HTTPS, email, backup and restore.

## Where the project stands

Compasify is at **0.1, before its first release**. There is a lot to use already, and there are rough edges. Try it with test data first.

| Status | What it covers |
| :--- | :--- |
| **Ready to try** | Everything in the feature tables above |
| **Limited pilots** | Two-way Redmine sync; direct import from Jira, Linear, GitHub, GitLab, Trello, Asana, ClickUp, monday.com, YouTrack, OpenProject and Plane; custom WebAssembly apps, which don't run in production yet |
| **Off by default** | CRM, goals, resources, financials, governance, discovery, project health, service desk |
| **Not there yet** | SAML and passkey sign-in, mobile apps, an app marketplace |

The [connector catalog](docs/connector-catalog.md) and [app guide](docs/app-development.md) list the exact limits of the pilots.

## Under the hood

```mermaid
flowchart LR
    People["People<br/>React 19 + Inertia"] --> App
    Agents["AI agents<br/>MCP + CLI"] --> App
    Tools["Your tools<br/>REST + webhooks"] --> App
    App["Compasify<br/>one Rust binary"] --> PG[("PostgreSQL")]
    App --> Redis[("Redis")]
    App -. optional .-> AI["AI provider<br/>cloud or local"]
```

One Rust binary runs the web server, queue workers, WebSocket server and scheduler. The CQL parser, scheduling engine, design engine and integrations are separate crates, so you can work on one without learning all of them. The scheduling and design engines also compile to WebAssembly and run in the browser.

The app is built with [Laravel for Rust](https://crates.io/crates/laravel-rust), React, TypeScript, Tailwind CSS, Tiptap and Yjs. The [architecture guide](docs/ARCHITECTURE.md) has the full map.

## Build it with us

Compasify is young, so early contributors can still shape it. You don't need to know Rust to help.

| If you enjoy | You could start with |
| :--- | :--- |
| **Rust** | Take a [connector](docs/connector-catalog.md) from pilot to dependable, or extend [CQL](crates/cql) |
| **React and TypeScript** | Improve a board, the editor or keyboard access, guided by the [design system](DESIGN.md) |
| **AI agents** | Connect your assistant, find what it can't do, and improve the [MCP server](crates/compasify-mcp) |
| **Languages** | Add a translation beside [English and Vietnamese](resources/js/i18n) |
| **Running servers** | Follow the self-hosting guide on your setup and tell us where it falls short |
| **Using good tools** | Try it for an hour and [report the first thing that annoyed you](https://github.com/compasify/compasify/issues/new/choose) |

Start with the [contributing guide](CONTRIBUTING.md), then look for a [good first issue](https://github.com/compasify/compasify/issues?q=is%3Aissue%20state%3Aopen%20label%3A%22good%20first%20issue%22).

**Not ready to contribute?** A star helps other people find the project.

## Security

Please report vulnerabilities privately, as described in the [security policy](SECURITY.md).

## Thanks

Compasify stands on the work of many open-source projects, including [PlannerCraft](https://github.com/DVP-Th30/plannercraft) for scheduling and project files, [draw.io](https://github.com/jgraph/drawio) for diagrams, [Univer](https://github.com/dream-num/univer) for spreadsheets, and [Tiptap](https://github.com/ueberdosis/tiptap) and [Yjs](https://github.com/yjs/yjs) for the editor.

## License

[MIT](LICENSE.md). Bundled third-party files keep their own licenses, which are stored beside them.

Product names and logos shown here are trademarks of their owners and are used only to identify those products. Compasify is not affiliated with or endorsed by them.
