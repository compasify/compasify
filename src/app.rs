use laravel::cookie::EncryptCookies;
use laravel::foundation::ApplicationBuilder;
use laravel::{Application, inertia, model};

use crate::http::middleware::{HandleInertiaRequests, ensure_active_user, example_middleware};
use crate::models::User;
use crate::routes;

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .booted(|_| async {
            if laravel::foundation::host().is_some_and(|host| host.is_server() || host.is_worker()) {
                Box::pin(crate::actions::apps::packages::check_node()).await?;
                Box::pin(crate::actions::apps::host::discover()).await?;
            }
            Ok(())
        })
        .with_schema(laravel::db::schema!("database/schema"))
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_routing(|routing, config| {
            routing
                .web(routes::web::routes)
                .api(routes::api::routes)
                .api_prefix("/api/v1")
                .routes(routes::webhooks::routes)
                .routes(crate::http::handlers::wasm_apps::assets)
                .routes(routes::oauth::routes)
                .channels(routes::channels::routes)
                .health("/up");

            #[cfg(feature = "agent-runtime")]
            routing.routes(routes::mcp::routes);

            if config.app.debug {
                routing.routes(routes::dev::routes);
            }
        })
        .with_middleware(|middleware, _| {
            middleware.prepend(crate::http::handlers::wasm_apps::isolate);
            middleware.replace(EncryptCookies::except(["theme", "locale", "density"]));
            middleware.web(|web| {
                web.append(ensure_active_user::ensure_active_user)
                    .append(inertia::middleware(HandleInertiaRequests))
                    .append(example_middleware);
            });
        })
}

pub fn create() -> Application {
    configure().create()
}
