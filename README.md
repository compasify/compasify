<p align="center"><a href="https://laravel.com" target="_blank"><img src="https://raw.githubusercontent.com/laravel/art/master/logo-lockup/5%20SVG/2%20CMYK/1%20Full%20Color/laravel-logolockup-cmyk-red.svg" width="400" alt="Laravel Logo"></a></p>

## About Laravel

Laravel for Rust is a full-stack web framework built for ambitious applications. We believe building software should be a productive, rewarding experience from day one. Laravel gives you everything you need out of the box by handling the foundational pieces of modern web development, such as:

- [Simple, fast routing engine](https://laravel.com/rust/docs/routing).
- Modern frontends in React or Vue with [Inertia](https://laravel.com/rust/docs/inertia).
- Expressive [request validation](https://laravel.com/rust/docs/validation).
- Multiple back-ends for [session](https://laravel.com/rust/docs/session) and [cache](https://laravel.com/rust/docs/cache) storage.
- Expressive, intuitive [database ORM](https://laravel.com/rust/docs/models).
- Database agnostic [schema migrations](https://laravel.com/rust/docs/migrations).
- [Robust background job processing](https://laravel.com/rust/docs/queues).
- [Concurrent task management](https://laravel.com/rust/docs/tasks).
- [Durable, fault-tolerant workflows](https://laravel.com/rust/docs/workflows).
- [Real-time event broadcasting](https://laravel.com/rust/docs/broadcasting).

Laravel is accessible, powerful, and provides tools required for large, robust applications.

## Docker development

With Docker Desktop running, start the development stack from the project root:

```bash
npm run docker:dev
```

Alternatively, run `docker compose -f docker-compose.dev.yml up --build` directly. The first run builds the development image, installs JavaScript dependencies, compiles Rust, and applies migrations; it can take a while. The app is available at <http://localhost:8000>. Stop it with Ctrl+C or `npm run docker:stop` from another terminal.

Source files are mounted into the container. Frontend edits are served by the dev server; Rust edits trigger an incremental recompile and restart the server, queue worker, Reverb, and scheduler. There is no Docker image rebuild for ordinary source changes. Rust recompilation and restarts are still required. The dev stack uses polling to detect edits from Windows; this can use extra CPU.

Development data and caches use separate Docker volumes from the production Compose stack. They persist across stops. The development stack binds its ports to localhost; stop any conflicting services or set `APP_PORT`, `REVERB_EXTERNAL_PORT`, and `VITE_DEV_PORT` in `.env` before starting. Database credentials can be set with `POSTGRES_DB`, `POSTGRES_USER`, and `POSTGRES_PASSWORD` before the database volume is first created. The default application key and credentials are for local development only.

The dev image is rebuilt when its Dockerfile changes. JavaScript dependencies are installed on each start; Rust dependencies and build artifacts are cached in Docker volumes. If a new migration is added while the stack is already running, apply it explicitly:

```bash
docker compose -f docker-compose.dev.yml exec app cargo run -- migrate --force
```

The development stack reads the project `.env` when present, but its Compose environment overrides connection settings needed inside Docker. The existing `Dockerfile` and `docker-compose.yml` remain the production configuration.

## Learning Laravel

Laravel for Rust has extensive and thorough [documentation](https://laravel.com/rust/docs), making it a breeze to get started with the framework. If you're new to Laravel for Rust, start with the [installation guide](https://laravel.com/rust/docs/installation).

## Code of Conduct

In order to ensure that the Laravel community is welcoming to all, please review and abide by the [Code of Conduct](https://laravel.com/docs/contributions#code-of-conduct).

## Security Vulnerabilities

Please review [our security policy](https://github.com/laravel/rust/security/policy) on how to report security vulnerabilities.

## License

Laravel for Rust is open-sourced software licensed under the [MIT license](https://opensource.org/licenses/MIT).
