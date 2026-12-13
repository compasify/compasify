# Redmine issue links after migration

An imported issue keeps its source ID as `#1234` in
`sync_redmine_issue_redirects.external_key`. The key is **not** globally unique.
The alias is the pair (Redmine connection, source ID); never select the first
matching ID from another instance. The authenticated route checks the active
organization, the current issue mapping, project permissions and issue security
on each request. It redirects to the current Compasify key after an issue move.
A missing, ambiguous or inaccessible target must not be redirected by guesswork.

## Retain the old host

External bookmarks cannot be changed by the importer. Once the cutover owner
has verified the mapping, configure each old Redmine host (and installation
prefix) separately. For example, for **one** approved instance whose local
connection ID is **42**, adapt this Nginx rule on its old HTTPS virtual host:

```nginx
location ~ ^/issues/([1-9][0-9]*)/?$ {
    if ($request_method !~ ^(GET|HEAD)$) { return 405; }
    return 302 https://compasify.example.invalid/legacy/redmine/42/issues/$1;
}
```

Use the actual fixed Compasify origin, not a user-supplied host or destination.
Discard source query parameters. Do not redirect API requests, uploads or write
operations. Keep the old DNS name and TLS certificate active while external
links exist. Test an authorized user, a denied user, and an issue after a key
change before switching traffic. This documentation does **not** enable a rule.

## Dependency semantics

The second pass records parent links separately from directional blocks,
precedes, duplicates, relates and copied-to links. Inverse relation names swap
endpoints. Only blocks and precedes constrain the schedule. A signed Redmine
delay of `+2d` is represented as two 480-minute **working** days in the current
planning calendar. For parallel links, Gantt and issue details keep the two
identities while the stricter finish-to-start delay governs calculation.
`sync_relation_reports` contains only source IDs, relation type, delay and
a reason for unapplied edges, scoped by connection. Resolve out-of-scope
references, hierarchy conflicts and cycles before considering cutover.
