# Agent Runtime boundary

Compasify enables the internal `agent-runtime` Cargo feature by default. A
self-hosted build that excludes this crate can use
`cargo build -p compasify --no-default-features`. The standard app and legacy
non-runtime integrations remain available. The database migrations and historical
records are retained; not compiling the crate does not drop stored data.

With the feature present, the default is enabled in both Project Settings and
Profile Settings. A project administrator can turn it off for the project.
A user can turn it off for their own sponsored agents. Both settings must
allow the run; neither can override the other. Disabling keeps audit history,
and enabling again requires a fresh run instead of reviving prior authority.

The host resolves the verified sponsor and tenant and locks the settings in
the run transaction. The crate provides contracts, consent composition,
generation fences and limits, but has no DB or provider dependencies. Turning
the feature on does not connect a provider or enable issue writes. Future
worker/provider paths must share the host's admission and generation checks;
provider configuration and write approval are separate.
