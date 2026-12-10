use std::{env, fs, io, path::Path};

type Asset = (String, &'static str, bool);

fn assets(dist: &Path) -> io::Result<Vec<Asset>> {
    let mut files = Vec::new();
    for (directory, prefix) in [(dist.to_owned(), ""), (dist.join("assets"), "assets/")] {
        for entry in fs::read_dir(directory)? {
            let entry = entry?;
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| io::Error::other("Non-UTF-8 frontend asset name"))?;
            let kind = entry.file_type()?;
            if name == "assets" && prefix.is_empty() && kind.is_dir() {
                continue;
            }
            if !kind.is_file()
                || !name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
            {
                return Err(io::Error::other("Unexpected entry in the frontend build"));
            }
            let (stem, extension) = name
                .rsplit_once('.')
                .ok_or_else(|| io::Error::other("Missing frontend asset extension"))?;
            let mime = match extension {
                "js" => "text/javascript; charset=utf-8",
                "css" => "text/css; charset=utf-8",
                "svg" => "image/svg+xml",
                "png" => "image/png",
                "ico" => "image/x-icon",
                "woff2" => "font/woff2",
                "html" if prefix.is_empty() && stem == "index" => continue,
                _ => {
                    return Err(io::Error::other(format!(
                        "Unknown frontend asset type: {name}"
                    )));
                }
            };
            let immutable = !prefix.is_empty();
            if immutable
                && stem
                    .len()
                    .checked_sub(9)
                    .and_then(|offset| stem.as_bytes().get(offset))
                    != Some(&b'-')
            {
                return Err(io::Error::other(format!(
                    "Expected a content hash in {name}"
                )));
            }
            files.push((format!("{prefix}{name}"), mime, immutable));
        }
    }
    files.sort_unstable();
    Ok(files)
}

fn main() -> io::Result<()> {
    if env::var_os("CARGO_FEATURE_HEADLESS").is_none() {
        return Ok(());
    }
    let dist = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/frontend/dist");
    println!("cargo:rerun-if-changed={}", dist.display());
    let files = assets(&dist).map_err(|error| {
        io::Error::other(format!(
            "Build the Vue frontend first with `pnpm build`: {error}"
        ))
    })?;
    let index = fs::read_to_string(dist.join("index.html"))?;
    if !index.contains("__TAURI_STYLE_NONCE__")
        || !files
            .iter()
            .any(|(name, _, hashed)| *hashed && name.ends_with(".js") && index.contains(name))
    {
        return Err(io::Error::other(
            "Expected the current Vue production index and its hashed entrypoint. Run `pnpm build`.",
        ));
    }
    let mut source = String::from("static ASSETS: &[(&str, &str, bool, &[u8])] = &[\n");
    for (name, mime, immutable) in files {
        use std::fmt::Write;
        writeln!(
            source,
            "({name:?},{mime:?},{immutable},include_bytes!({:?})),",
            dist.join(&name)
        )
        .expect("write to String");
    }
    source.push_str("];");
    let output = env::var_os("OUT_DIR").expect("Cargo OUT_DIR");
    fs::write(Path::new(&output).join("frontend_assets.rs"), source)
}
