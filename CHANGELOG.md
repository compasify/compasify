# Changelog

## 0.1.0 (Unreleased)

Read [docs/UPGRADE.md](docs/UPGRADE.md) before updating an existing installation.

### Added

- Chat: public and private channels, project channels, direct and group messages, threads, mentions, reactions, files, pins and search. Issue and document links show as cards to people who may open them, and a message can become an issue.
- Owners can disable or delete their organization, and system administrators can create, disable and delete any organization from the system overview. A deleted organization can be restored for 30 days.
- An LDAP directory can remove people it no longer returns from its organization instead of suspending their account everywhere.
- nginx sample, backup and restore scripts, and a [self-hosting guide](docs/self-hosting.md).
- Custom CA certificate for the SMTP server in System Settings.
- `MAIL_ALLOWED_RECIPIENTS`, the only addresses that receive real email. Development instances email nobody until it is set.
- SMTP through environment variables with `MAIL_MAILER=smtp`.
- `TRUSTED_PROXIES`, so rate limits see the real client address behind a proxy.
- Limit of 5 password reset requests a minute for each address.
- CI builds the Docker image, starts the Compose stack, and runs the whole frontend test suite.

### Changed

- Docker Compose requires `APP_KEY`, `POSTGRES_PASSWORD` and `REVERB_APP_SECRET`, publishes ports on `127.0.0.1`, passes optional settings to the app containers, rotates logs, and runs the app as an unprivileged user.
- The browser finds Reverb at the address of the page, so one image works on any host.
- With S3 storage, profile pictures, logos, project images, branding, Jira import files and attachments from forms, email and imports also go to the bucket. They used to stay on the server's disk. Files saved earlier stay where they are and remain readable.
- Several schedulers can run at once: each scheduled run is claimed through the shared cache.
- Public registration is closed on new installations.
- Emails share one redesigned layout with the Compasify logo, including password reset and address verification, which now follow the language of the account.
- Adding members to a project searches people and groups and adds several at once. Every field that picks a person, such as the assignee, can be searched by name or email, with or without Vietnamese marks.
- Fields that pick a person no longer offer suspended accounts.
- Docs emails go through the queue, so saving a page no longer waits for the mail server.

### Removed

- The hourly sample `inspire` task.

### Security

- Outside the `local` and `testing` environments, the app refuses to start with the previously published `APP_KEY` or Reverb secret.
- Each two-factor code signs in only once, and turning two-factor authentication on or off signs out other browsers. Everyone who had it on sets it up again after upgrading.
- Two-factor authentication can be turned off from the profile page again. The dialog used to close without sending anything.
- SMTP credentials are never sent over an unencrypted connection.
- Webhooks with an empty secret are rejected.
- `/_dev/mailbox` exists only in the `local` and `testing` environments with debug on.
