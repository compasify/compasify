# Redmine import from the admin screen

The admin screen (**Admin → Sync → Redmine**) scans a live Redmine server through its REST API and imports the approved projects. The import runs in the background. The screen shows its progress and a result for each source project.

## What is imported

| Redmine | Compasify |
| --- | --- |
| Created, updated and closed dates | Created, updated and resolved dates |
| Public notes and attribute changes | Comments and activity history, with the original date and author name |
| Target version | Release with the same name, created when it is missing |
| Category | Component with the same name, created when it is missing |
| % done | Manual progress |
| Custom field values | Custom fields limited to the target projects |
| Subprojects | Parent project, when both projects are imported to different targets that have no parent yet |
| Private issues | Issues in the restricted security level `Redmine private (KEY)` |
| Time entries | Work logs on the day the time was spent (stored as 12:00 UTC) |
| Wiki pages, attachments | Docs pages and issue attachments |

Private notes are never imported. The result shows how many were left out.

## Private issues

Only project administrators, the reporter and the assignee can see issues in the restricted level. The import creates a security scheme when the project has none. A private issue is left out, and reported, when the import cannot restrict it. This happens when every signed-in user administers the project, or when somebody added other members to the level.

An unmapped Redmine author becomes the person who runs the import. Map users first if reporters must keep access.

## Custom fields

Redmine only lists field types to an administrator API key. With any other key, the values are stored as text. A field that only some Redmine roles can see is not imported.

## Text formatting

Choose the format that the Redmine server uses. With Markdown, the import also understands the Textile forms people often mix in: `h3.` headings, `!picture.png!` and `** item`. Pictures appear in the text after attachments are imported.

## Running it again

Each imported record keeps its Redmine ID, so a second run skips what exists. Comments and attachments from older imports have no ID; they are recognised once by their content. Issues imported by an older version, which look newer than their Redmine source, get their original dates and any missing version, category, custom fields and progress. Changes made here are kept.

If a run stops, use **Continue import**. The background worker and the scheduler must be running. The scheduler restarts a run whose worker disappeared.

## Access to an internal Redmine server

Set `REDMINE_PRIVATE_ORIGINS` for a server on a private address, and `REDMINE_HTTP_ORIGINS` for one without HTTPS. Both take exact origins separated by commas, for example `http://redmine.internal:3000`. Spaces around an entry are ignored.

If the screen reports that access is denied, open **Apps & Integrations** and check that the Redmine app is enabled and covers the target projects.

For links to old issues, see [REDMINE_LEGACY_LINKS.md](REDMINE_LEGACY_LINKS.md).
