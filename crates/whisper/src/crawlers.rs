//! What an extension says that crawlers may not read, as commands show it
//! (specs/038-sitemaps-discovery/contracts/whisper-cli.md).

use domain::configuration::{CrawlerPath, Rules};
use domain::extension::Manifest;
use serde_json::{Map, Value, json};

/// What crawlers may not read because of the extension with `manifest`, for people; nothing if it says nothing.
pub fn lines_of(manifest: &Manifest) -> String {
    let rules = &manifest.crawlers;
    if rules.is_empty() {
        return String::new();
    }
    let line = |(who, rules): (&str, &Rules)| {
        let paths: Vec<_> = rules.disallow().iter().map(CrawlerPath::as_str).collect();
        (!paths.is_empty()).then(|| format!("  {who}: {}\n", paths.join(", ")))
    };
    let named = rules.named().iter();
    let named = named.map(|(name, rules)| (name.as_str(), rules));
    let lines = std::iter::once(("all", rules.all())).chain(named);
    std::iter::once("tells crawlers in robots.txt what not to read\n".to_owned())
        .chain(lines.filter_map(line))
        .collect()
}

/// The same for programs; `null` if it says nothing.
pub fn json_of(manifest: &Manifest) -> Value {
    let rules = &manifest.crawlers;
    let paths = |rules: &Rules| -> Vec<Value> {
        let paths = rules.disallow().iter();
        paths.map(|path| json!(path.as_str())).collect()
    };
    let named = rules.named().iter();
    let named: Map<_, _> = named
        .map(|(name, rules)| (name.to_string(), json!({ "disallow": paths(rules) })))
        .collect();
    let said = json!({ "disallow": paths(rules.all()), "crawlers": named });
    if rules.is_empty() { Value::Null } else { said }
}
