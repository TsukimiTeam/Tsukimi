use std::{collections::BTreeSet, env, fs, path::PathBuf};
use tsukimi_market::{Category, parse};
use url::Url;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(
        env::args_os()
            .nth(1)
            .ok_or("supply the reviewed Markdown directory")?,
    );
    let base = Url::parse("https://github.com/yhArcadia/Yunzai-Bot-plugins-index/blob/main/")?;
    let mut unique = BTreeSet::new();
    let mut unresolved = BTreeSet::new();
    let mut unsupported_file_providers = BTreeSet::new();
    let mut entries = 0;
    for category in Category::ALL {
        let document = parse(
            &fs::read(root.join(category.file))?,
            category,
            &base.join(category.file)?,
        )?;
        entries += document.items.len();
        for item in document.items {
            match item.coordinate {
                None => {
                    unresolved.insert(item.id.clone());
                }
                Some(coordinate) if item.javascript && coordinate.file_url(None).is_none() => {
                    unsupported_file_providers.insert(item.id.clone());
                }
                Some(_) => {}
            }
            unique.insert(item.id);
        }
        println!("{}", serde_json::to_string(&document.diagnostics)?);
    }
    println!("candidate_entries={entries} unique={}", unique.len());
    println!(
        "source_not_identified={} file_provider_unverified={}",
        unresolved.len(),
        unsupported_file_providers.len()
    );
    Ok(())
}
