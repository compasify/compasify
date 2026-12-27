# Contributing to Compasify

Thanks for helping. Bug reports, translations, documentation, design feedback and code are all welcome.

## Before you start

- **Small fix?** Open a pull request directly.
- **New feature or a change in behavior?** Open an issue first, so we can agree on the direction before you spend time on it.
- **Security problem?** Do not open an issue. Follow the [security policy](SECURITY.md).

Issues and pull requests are in English. Some older planning documents are in Vietnamese; ask in an issue if you need one explained.

## Set up

Follow [docs/development.md](docs/development.md). The recommended setup runs PostgreSQL and Redis in Docker and the app on your machine. If you don't want to install Rust, use the full Docker setup.

## Find your way around

| Path | What is there |
| :--- | :--- |
| `src/` | The app that joins everything together: configuration, middleware and routes |
| `crates/` | Domain modules, engines and integrations |
| `resources/js/` | The React interface; translations are in `resources/js/i18n/` |
| `database/migrations/` | Database changes |
| `tests/` | Integration tests, grouped by domain |

Three documents save a lot of guessing:

- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) explains how the parts fit together.
- [DECISIONS.md](DECISIONS.md) records decisions already made. The newest entry on a topic wins.
- [DESIGN.md](DESIGN.md) describes the interface. Read it before changing a screen.

[AGENTS.md](AGENTS.md) holds the code conventions, for people and coding agents alike. Its rules about sharing build folders only matter when several agents work on the same machine.

## Check your change

Run the checks for the part you touched.

```bash
# Frontend
npm run types:check
npm run check
npx vp test run path/to/file.test.tsx

# Rust
cargo fmt --check
cargo clippy --lib
cargo test -p cql                       # one crate
cargo test --test docs some_module::    # one group of integration tests
```

Integration tests need PostgreSQL. Add tests for changed behavior, and put new integration tests in an existing folder under `tests/`. If you add interface text, add it to both `en.ts` and `vi.ts`; say so in the pull request if you need help with the Vietnamese.

## Open a pull request

- Keep it to one topic.
- If you change `README.md`, update `README.vi.md` too, or ask for help with the Vietnamese.
- Use a [conventional commit](https://www.conventionalcommits.org) title, such as `fix(docs): keep the cursor after undo`.
- Explain what changed and why. Add before and after screenshots for interface changes.
- Never include passwords, tokens, customer data or internal addresses, including in tests and screenshots.

You may use AI tools. You are responsible for understanding and testing what you submit.

By contributing, you agree that your work is released under the [MIT license](LICENSE.md) and that you follow the [code of conduct](CODE_OF_CONDUCT.md).
