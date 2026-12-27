use laravel::config::mail::MailerConfig;
use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::cookie::EncryptCookies;
use laravel::foundation::{ApplicationBuilder, ServiceProvider};
use laravel::http::middleware::{ConvertEmptyStringsToNull, TrimStrings};
use laravel::{Application, inertia, model};

use crate::config::deployment::{self, ProxyConfig};
use crate::http::middleware::{
    HandleInertiaRequests, ensure_active_user, example_middleware, hide_disabled_modules, maintenance_mode,
    normalize_input,
};
use crate::models::User;
use crate::routes;
use crate::services::system_mail::SystemMailTransport;

laravel::db::migrations!(fn migrations = "database/migrations");

const DOMAIN_CRATES: &[&str] = &[
    "compasify_core",
    "compasify_approvals",
    "compasify_work_core",
    "compasify_docs",
    "compasify_apps",
    "compasify_work",
    "compasify_integrations",
    "compasify_automation",
    "compasify_agents",
    "compasify_chat",
];

/// Registers config sections, services, event listeners, console commands, and
/// scheduled tasks defined inside Compasify's core workspace domain crates.
struct DomainCratesProvider;

impl ServiceProvider for DomainCratesProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        for crate_name in DOMAIN_CRATES {
            config.discover(crate_name, env);
        }
    }

    fn register(&self, app: &mut Registrar) {
        for crate_name in DOMAIN_CRATES {
            app.discover(crate_name);
        }
    }
}

pub fn configure() -> ApplicationBuilder {
    crate::bridges::docs::register_docs_host();
    crate::bridges::apps::register_apps_host();
    crate::bridges::work::register_work_host();
    crate::bridges::automation::register_automation_host();
    crate::bridges::agents::register_agents_host();
    crate::bridges::chat::register_chat_host();
    compasify_apps::register_legacy_plugin_check(|id| {
        crate::services::plugin_registry::global_registry().get(id).is_some()
    });

    Application::configure()
        .with_config(|config, _env| {
            config.mail.add_mailer("system", MailerConfig::custom("system"));
            config.mail.default = "system".to_owned();
        })
        .with_services(|app| {
            app.mail()
                .extend("system", async |_app, _mailer| Ok(SystemMailTransport::from_env()));
        })
        .with_providers(|providers| {
            providers.add(DomainCratesProvider);
        })
        .with_migrations(migrations())
        .booted(|_| async {
            deployment::refuse_placeholder_secrets(&laravel::config())?;
            if laravel::foundation::host().is_some_and(|host| host.is_server() || host.is_worker()) {
                Box::pin(crate::actions::apps::packages::check_node()).await?;
                Box::pin(crate::actions::apps::host::discover()).await?;
            }
            Ok(())
        })
        .with_schema(laravel::db::schema!("database/schema"))
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
            for crate_name in DOMAIN_CRATES {
                auth.discover(crate_name);
            }
        })
        .with_routing(|routing, config| {
            routing
                .web(routes::web::routes)
                .api(routes::api::routes)
                .api_prefix("/api/v1")
                .routes(routes::webhooks::routes)
                .routes(crate::http::handlers::wasm_apps::assets)
                .channels(routes::channels::routes)
                .health("/up");

            #[cfg(feature = "agent-runtime")]
            routing.routes(routes::mcp::routes);

            // The mailbox lists password reset links without a login.
            if config.app.debug && deployment::is_development(config) {
                routing.routes(routes::dev::routes);
            }
        })
        .with_middleware(|middleware, config| {
            let proxies = &config.section::<ProxyConfig>().trusted;
            if !proxies.is_empty()
                && let Err(error) = middleware.try_trust_proxies(proxies)
            {
                panic!("TRUSTED_PROXIES is invalid: {error}");
            }
            middleware.prepend(crate::http::handlers::wasm_apps::isolate);
            middleware.remove::<TrimStrings>();
            middleware.remove::<ConvertEmptyStringsToNull>();
            middleware.append(hide_disabled_modules);
            middleware.append(normalize_input);
            middleware.replace(EncryptCookies::except(["theme", "locale", "density"]));
            middleware.web(|web| {
                web.append(ensure_active_user::ensure_active_user)
                    .append(inertia::middleware(HandleInertiaRequests))
                    .append(maintenance_mode::enforce_maintenance_mode)
                    .append(example_middleware);
            });
        })
}

pub fn create() -> Application {
    configure().create()
}
