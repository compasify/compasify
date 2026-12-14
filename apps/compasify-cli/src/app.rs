//! Only dev/publish resolve credentials. All other app commands are local.
mod new;
mod project;
mod upload;
#[cfg(feature = "wasm-tests")]
mod wasm;
mod watch;

use integration_sdk::{
    app_manifest::{AppManifest, FILE_NAME, Runtime},
    app_package as cpk,
};
use std::{fs, io::Write, path::Path};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn save(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut out = options.open(path)?;
    out.write_all(bytes)?;
    out.sync_all()?;
    Ok(())
}

fn key(path: &str) -> Result<String> {
    Ok(String::from_utf8(cpk::read_file(Path::new(path))?).map_err(|_| "invalid key encoding")?)
}

fn wasm_manifest() -> Result<AppManifest> {
    let manifest =
        AppManifest::parse(&cpk::read_file(Path::new(FILE_NAME))?).map_err(|_| "invalid compasify-app.json")?;
    if !manifest.targets.contains(&Runtime::Wasm) {
        return Err("native-only apps cannot be tested as Wasm or packed into a .cpk".into());
    }
    Ok(manifest)
}

fn output_dir(name: &str) -> Result<&Path> {
    let dir = Path::new(name);
    if let Err(err) = fs::create_dir(dir)
        && err.kind() != std::io::ErrorKind::AlreadyExists
    {
        return Err(err.into());
    }
    if !dir.symlink_metadata()?.is_dir() {
        return Err("expected a regular directory".into());
    }
    Ok(dir)
}

fn keygen(path: Option<&&str>) -> Result<()> {
    let path = match path {
        Some(path) => Path::new(path).to_path_buf(),
        None => output_dir("keys")?.join(format!("{}.pem", wasm_manifest()?.id)),
    };
    let (private, public) = cpk::generate_key()?;
    save(&path, private.as_bytes())?;
    println!("Ed25519 public key: {public}");
    Ok(())
}

fn sign(bytes: &[u8], pem: &str) -> Result<Vec<u8>> {
    let signed = cpk::sign(bytes, &key(pem)?)?;
    cpk::verify(&signed)?;
    Ok(signed)
}

async fn pack(signing: Option<&&str>) -> Result<()> {
    let manifest = wasm_manifest()?;
    let unsigned = if project::is_project()? {
        let component = project::build(&manifest)?;
        let archive = cpk::pack_project(Path::new("."), &manifest, &component, None)?;
        // Verify the identical Component that will be signed. Never repack
        // from mutable developer files or read a key until both suites pass.
        if signing.is_some() {
            #[cfg(feature = "wasm-tests")]
            {
                project::test(&manifest)?;
                wasm::check(&manifest, &component).await?;
            }
            #[cfg(not(feature = "wasm-tests"))]
            return Err("project signing requires compasify-cli --features wasm-tests".into());
        }
        archive
    } else {
        cpk::pack(Path::new("."), None)?
    };
    let bytes = match signing {
        Some(path) => sign(&unsigned, path)?,
        None => unsigned,
    };
    let (id, version) = cpk::identity(&bytes)?;
    let path = output_dir("dist")?.join(format!("{id}-{version}.cpk"));
    save(&path, &bytes)?;
    println!("{} sha256:{}", path.display(), cpk::digest(&bytes));
    Ok(())
}

pub async fn run(args: Vec<String>) -> Result<()> {
    let args = args.iter().map(String::as_str).collect::<Vec<_>>();
    match args.as_slice() {
        ["new", rest @ ..] => new::run(rest)?,
        ["dev", rest @ ..] => watch::run(rest).await?,
        ["publish", rest @ ..] => upload::publish(rest).await?,
        ["keygen"] | ["keygen", _] => keygen(args.get(1))?,
        ["test", "--wasm"] => {
            let manifest = wasm_manifest()?;
            #[cfg(feature = "wasm-tests")]
            wasm::run(&manifest).await?;
            #[cfg(not(feature = "wasm-tests"))]
            {
                let _ = manifest;
                return Err("rebuild compasify-cli with --features wasm-tests to run Component tests".into());
            }
        }
        ["pack"] | ["pack", "--sign", _] => pack(args.get(2)).await?,
        ["sign", input, "--key", pem, "--out", output] => {
            let bytes = sign(&cpk::read_file(Path::new(input))?, pem)?;
            save(Path::new(output), &bytes)?;
            println!("{output} sha256:{}", cpk::digest(&bytes));
        }
        ["verify", path] | ["verify", path, "--public-key", _] => {
            let verified = cpk::verify(&cpk::read_file(Path::new(path))?)?;
            if args.get(3).is_some_and(|p| *p != verified.public_key) {
                return Err("unexpected public key".into());
            }
            println!(
                "{}@{} sha256:{} signer:{} (signature only; no trust or runtime approval)",
                verified.manifest.id, verified.manifest.version, verified.digest, verified.public_key
            );
        }
        _ => {
            return Err(
                "app new NAME [OPTIONS] | dev --server URL --organization ID [--reset-data] [--once] | publish --server URL [--file FILE] | keygen [KEY] | test --wasm | pack [--sign KEY] | sign INPUT --key KEY --out FILE | verify FILE [--public-key HEX]"
                    .into(),
            );
        }
    }
    Ok(())
}
