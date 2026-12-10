use std::{
    env, fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};
use tsukimi_market::{Policy, Registry};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = env::args_os().skip(1).map(PathBuf::from);
    let policy: Policy = serde_json::from_slice(&fs::read(
        arguments.next().ok_or("expected owner policy path")?,
    )?)?;
    let manifest = fs::read(arguments.next().ok_or("expected registry.json path")?)?;
    let signature = fs::read_to_string(arguments.next().ok_or("expected registry.json.sig path")?)?;
    let parsed = Registry::decode(&manifest)?;
    let timestamp = i64::try_from(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())?;
    policy.verify(&parsed, &manifest, signature.trim(), timestamp)?;
    if let Some(previous) = arguments.next() {
        let bytes = fs::read(previous)?;
        let signature =
            fs::read_to_string(arguments.next().ok_or("expected previous signature path")?)?;
        let previous = Registry::decode(&bytes)?;
        policy.verify(&previous, &bytes, signature.trim(), previous.generated_at)?;
        parsed.successor(&previous)?;
        println!(
            "Accepted successor with {} active advisories",
            parsed.active_advisories().count()
        );
    }
    if arguments.next().is_some() {
        return Err("unexpected arguments".into());
    }
    println!(
        "Registry domain {}: signed sequence {} ({} listing records)",
        parsed.registry_id,
        parsed.sequence,
        parsed.plugins.len()
    );
    Ok(())
}
