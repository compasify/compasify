//! Embedded scaffold. No project code, network, shell or Git is invoked here.
use super::{AppManifest, Result, cpk};
use integration_sdk::{app_database::Table, app_manifest::canonical_id};
use serde_json::json;
use std::{
    collections::BTreeSet,
    env, fs,
    io::{self, IsTerminal, Write},
    path::{Path, PathBuf},
};

macro_rules! template {
    ($name:literal) => {
        include_str!(concat!("../../templates/app/", $name, ".in"))
    };
}

const SDK: &str = env!("CARGO_PKG_VERSION");
const USAGE: &str =
    "app new NAME [--publisher NAME] [--with-ui] [--with-data] [--with-http] [--native-only] [--sdk-path DIR]";

fn label(v: &str) -> Result<&str> {
    if v.trim().is_empty() || v.len() > 200 || v.chars().any(char::is_control) {
        return Err("expected a non-empty label up to 200 bytes, without control characters".into());
    }
    Ok(v.trim())
}

fn id(name: &str) -> Result<String> {
    if name.starts_with('-') || name.contains(['/', '\\']) {
        return Err("use an app name, not a path or option".into());
    }
    let mut id = deunicode::deunicode(label(name)?)
        .split(|ch: char| !ch.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    id.make_ascii_lowercase();
    canonical_id(&id).map_err(|_| "expected an app id of 1–64 characters beginning with a letter")?;
    // Match native discovery, reserve built-in crate names, and reject names
    // that cannot also be Rust identifiers or portable directory names.
    const RESERVED: &str = "
        compasify native-apps http-probe test-cases app-runtime-wasm integration-sdk integration-sync
        integration-chat integration-confluence integration-gitlab integration-ldap integration-mail-ingest cql
        slack-chatops confluence-wiki dev-gitlab ldap-directory email-ingest oidc-sso oauth2-apps dev-github outbound-webhooks
        as async await break const continue crate dyn else enum extern false fn for if impl in let loop match mod move mut
        pub ref return self static struct super trait true type unsafe use where while abstract become box do final gen
        macro override priv try typeof unsized virtual yield
        app std core alloc proc-macro test cargo build deps examples incremental target rustc rustdoc con prn aux nul";
    if RESERVED.split_ascii_whitespace().any(|reserved| id == reserved)
        || id.starts_with("compasify-")
        || id.starts_with("sync-")
        || matches!(
            id.as_bytes(),
            [b'c', b'o', b'm', b'0'..=b'9'] | [b'l', b'p', b't', b'0'..=b'9']
        )
    {
        return Err(format!("reserved app id: {id}").into());
    }
    Ok(id)
}

fn prompt(question: &str, default: &str) -> Result<String> {
    print!("{question} [{default}]: ");
    io::stdout().flush()?;
    let mut response = String::new();
    if io::stdin().read_line(&mut response)? == 0 {
        return Err("input closed; no app created".into());
    }
    Ok(if response.trim().is_empty() {
        default
    } else {
        label(response.trim())?
    }
    .to_owned())
}

fn ask(question: &str) -> Result<bool> {
    match prompt(question, "no")?.to_ascii_lowercase().as_str() {
        "y" | "yes" => Ok(true),
        "n" | "no" => Ok(false),
        _ => Err("answer yes or no; no app created".into()),
    }
}

#[derive(Default)]
struct Options {
    publisher: String,
    display: String,
    ui: bool,
    data: bool,
    http: bool,
    native: bool,
    sdk: Option<PathBuf>,
}

fn options(name: &str, flags: &[&str]) -> Result<Options> {
    let mut o = Options {
        publisher: "Local developer".into(),
        display: label(name)?.into(),
        sdk: env::var_os("COMPASIFY_APP_SDK_PATH").map(PathBuf::from),
        ..Default::default()
    };
    if flags.is_empty() && io::stdin().is_terminal() && io::stdout().is_terminal() {
        o.display = prompt("Display name", &o.display)?;
        o.publisher = prompt("Publisher", &o.publisher)?;
        o.ui = ask("Include an issue detail panel?")?;
        o.data = ask("Declare a sample database table?")?;
        o.http = ask("Declare HTTP (currently unsupported by the host)?")?;
        return Ok(o);
    }
    let mut seen = BTreeSet::new();
    let mut it = flags.iter().copied();
    while let Some(flag) = it.next() {
        if !seen.insert(flag) {
            return Err("duplicate app new option".into());
        }
        match flag {
            "--publisher" | "--sdk-path" => {
                let value = it
                    .next()
                    .filter(|s| !s.starts_with("--") && !s.trim().is_empty())
                    .ok_or(USAGE)?;
                if flag == "--publisher" {
                    o.publisher = label(value)?.to_owned();
                } else {
                    o.sdk = Some(value.into());
                }
            }
            "--with-ui" => o.ui = true,
            "--with-data" => o.data = true,
            "--with-http" => o.http = true,
            "--native-only" => o.native = true,
            _ => return Err(USAGE.into()),
        }
    }
    Ok(o)
}

// Use a local Cargo patch, not a path dependency. The portable manifest
// stays compatible with the main workspace's trusted [patch.crates-io].
fn local_patch(path: &Path) -> Result<String> {
    let sdk = path.canonicalize()?;
    let text = fs::read_to_string(sdk.join("Cargo.toml"))?;
    let version = format!("version = \"{SDK}\"");
    if !sdk.join("src/lib.rs").is_file()
        || !text.lines().any(|line| line.trim() == "name = \"compasify-app-sdk\"")
        || !text.lines().any(|line| line.trim() == version)
    {
        return Err(format!("expected a trusted compasify-app-sdk {SDK} checkout").into());
    }
    let quoted = serde_json::to_string(sdk.to_str().ok_or("expected a UTF-8 SDK path")?)?;
    Ok(format!(
        "[patch.crates-io]\ncompasify-app-sdk = {{ path = {quoted} }}\n"
    ))
}

fn manifest(id: &str, o: &Options) -> Result<(Vec<u8>, Option<Vec<u8>>)> {
    let mut capabilities = vec!["issue:read"];
    let mut spec = json!({
      "manifest_version":1, "id":id, "version":"1.0.0",
      "targets": if o.native {vec!["native"]} else {vec!["native","wasm"]},
      "contract":{"entry":"run","input":"starter-command-v1","output":"starter-result-v1"},
      "slot":o.ui.then_some("issue_detail_panel")
    });
    if o.http {
        capabilities.push("http:outbound");
        spec["outbound"] = json!([{"destination":{"https":{"host":"api.example.com","port":443}},"secret_ref":null}]);
    }
    let mut migration = None;
    if o.data {
        capabilities.extend(["database:read", "database:write"]);
        let tables: Vec<Table> = serde_json::from_str(template!("migration.json"))?;
        let bytes = serde_json::to_vec(&tables)?;
        spec["database"] = json!({"sdk_version":1,"version":1,"tables":tables,
            "migrations":[{"version":1,"digest":cpk::digest(&bytes)}]});
        migration = Some(bytes);
    }
    spec["capabilities"] = json!(capabilities);
    let app = AppManifest::parse(&serde_json::to_vec(&spec)?).map_err(|e| format!("invalid template: {e:?}"))?;
    Ok((serde_json::to_vec(&app)?, migration))
}

pub(super) fn run(args: &[&str]) -> Result<()> {
    let [name, flags @ ..] = args else {
        return Err(USAGE.into());
    };
    let id = id(name)?;
    println!("App id: {id}");
    io::stdout().flush()?;
    let o = options(name, flags)?;
    let patch = o.sdk.as_deref().map(local_patch).transpose()?;
    let (manifest, migration) = manifest(&id, &o)?;
    let mut cargo = template!("Cargo.toml")
        .replace("@ID@", &id)
        .replace("@SDK@", SDK)
        .replace(
            "@CRATE_TYPES@",
            if o.native {
                r#"["rlib"]"#
            } else {
                r#"["cdylib", "rlib"]"#
            },
        );
    // Only escaped strings are used for local attribution. The server
    // determines the signing identity separately from a verified digest.
    cargo.push_str(&format!(
        "display-name = {}\npublisher = {}\n",
        serde_json::to_string(&o.display)?,
        serde_json::to_string(&o.publisher)?
    ));
    let ci = template!("ci.yml")
        .replace("@TARGET@", if o.native { "" } else { " --target wasm32-wasip2" })
        .replace(
            "@GUEST@",
            if o.native {
                ""
            } else {
                "          cargo +1.99.1 build --locked --release --lib --target wasm32-wasip2"
            },
        );
    let readme = template!("readme.md")
        .replace(
            "@WASM@",
            if o.native {
                "This app is native-only. It cannot be packed or uploaded."
            } else {
                template!("wasm.md")
            },
        )
        .replace("@SDK@", SDK)
        .replace("@ID@", &id);

    // Atomic reservation: do not populate existing paths, including symlinks.
    // Never recursively remove a user directory after an I/O error.
    let root = Path::new(&id);
    fs::create_dir(root).map_err(|err| format!("cannot create {id} (existing paths are never overwritten): {err}"))?;
    for folder in ["src", "tests", ".github", ".github/workflows"] {
        fs::create_dir(root.join(folder))?;
    }
    let write = |name: &str, bytes: &[u8]| super::save(&root.join(name), bytes);
    write("Cargo.toml", cargo.as_bytes())?;
    write("compasify-app.json", &manifest)?;
    write("src/lib.rs", template!("lib.rs").as_bytes())?;
    write(
        "tests/contract.rs",
        template!("contract.rs")
            .replace("@CRATE@", &id.replace('-', "_"))
            .as_bytes(),
    )?;
    write(".github/workflows/app.yml", ci.as_bytes())?;
    write(".gitignore", template!("gitignore").as_bytes())?;
    write("README.md", readme.as_bytes())?;
    if let Some(config) = patch {
        fs::create_dir(root.join(".cargo"))?;
        write(".cargo/config.toml", config.as_bytes())?;
    } else {
        println!(
            "SDK ={SDK}: until published, use a trusted SDK checkout via COMPASIFY_APP_SDK_PATH when generating the project."
        );
    }
    if let Some(bytes) = migration {
        fs::create_dir(root.join("migrations"))?;
        write("migrations/1.json", &bytes)?;
    }
    if o.ui {
        fs::create_dir(root.join("ui"))?;
        fs::create_dir(root.join("ui/dist"))?;
        write(
            "ui/dist/panel.js",
            template!("panel.js").replace("@ID@", &id).as_bytes(),
        )?;
    }
    if o.http {
        println!("HTTP is declared only. The host does not accept this capability.");
    }
    println!("Created {id}. Run: cd {id} && cargo test");
    Ok(())
}
