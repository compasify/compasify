//! Local commands intentionally run before resolving the MCP token or network.
use integration_sdk::app_package as cpk;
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

pub fn run(args: Vec<String>) -> Result<()> {
    let args = args.iter().map(String::as_str).collect::<Vec<_>>();
    match args.as_slice() {
        ["keygen", path] => {
            let (private, public) = cpk::generate_key()?;
            save(Path::new(path), private.as_bytes())?;
            println!("Ed25519 public key: {public}");
        }
        ["pack"] | ["pack", "--sign", _] => {
            let signing = args.get(2).map(|p| key(p)).transpose()?;
            let bytes = cpk::pack(Path::new("."), signing.as_deref())?;
            let (id, version) = cpk::identity(&bytes)?;
            let dist = Path::new("dist");
            fs::create_dir_all(dist)?;
            if !dist.symlink_metadata()?.is_dir() {
                return Err("expected a dist directory".into());
            }
            let path = dist.join(format!("{id}-{version}.cpk"));
            save(&path, &bytes)?;
            println!("{} sha256:{}", path.display(), cpk::digest(&bytes));
        }
        ["sign", input, "--key", pem, "--out", output] => {
            let bytes = cpk::sign(&cpk::read_file(Path::new(input))?, &key(pem)?)?;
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
                "app keygen KEY | pack [--sign KEY] | sign INPUT --key KEY --out FILE | verify FILE [--public-key HEX]"
                    .into(),
            );
        }
    }
    Ok(())
}
