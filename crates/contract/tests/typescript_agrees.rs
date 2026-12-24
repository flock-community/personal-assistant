//! The Rust and the TypeScript that Wirespec generates from `contract/session.ws` describe one wire: the same models,
//! fields, optionality, enum values, patterns and union variants. Read statically from both generated trees.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use regex::Regex;

#[derive(Debug, PartialEq)]
enum Model {
    Shape(Vec<(String, String)>),
    Enum(Vec<String>),
    Refined(String),
    Union(Vec<String>),
}

fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

/// Integer and Number are one `number` in TypeScript, so both sides are compared as `number`.
fn rust_type(rust: &str) -> String {
    if let Some(inner) = rust.strip_prefix("Option<").and_then(|t| t.strip_suffix('>')) {
        return format!("{}?", rust_type(inner));
    }
    if let Some(inner) = rust.strip_prefix("Vec<").and_then(|t| t.strip_suffix('>')) {
        return format!("{}[]", rust_type(inner));
    }
    match rust {
        "i64" | "i32" | "f64" | "f32" => "number".into(),
        "bool" => "boolean".into(),
        "String" => "string".into(),
        other => other.into(),
    }
}

fn ts_type(ts: &str) -> String {
    match ts.strip_suffix(" | undefined") {
        Some(inner) => format!("{}?", ts_type(inner)),
        None => ts.to_string(),
    }
}

fn rust_models() -> BTreeMap<String, Model> {
    let field = Regex::new(r#"#\[serde\(rename = "([^"]+)"\)\]\s*pub \w+: (.+),"#).unwrap();
    let label = Regex::new(r#"\n\s+"([^"]+)" => Some"#).unwrap();
    let pattern = Regex::new(r#"Regex::new\(r"(.*)"\)"#).unwrap();
    let variant = Regex::new(r"\n\s+(\w+)\(\w+\),").unwrap();
    let name = Regex::new(r"pub (?:struct|enum) (\w+)").unwrap();
    let dir = Path::new(pa_contract::GENERATED).join("model");
    let mut models = BTreeMap::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.file_name().unwrap() == "mod.rs" {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        let ty = name.captures(&text).unwrap()[1].to_string();
        let model = if text.contains("#[serde(untagged)]") {
            Model::Union(variant.captures_iter(&text).map(|c| c[1].to_string()).collect())
        } else if text.contains("impl Enum for") {
            Model::Enum(label.captures_iter(&text).map(|c| c[1].to_string()).collect())
        } else if text.contains("#[serde(transparent)]") {
            Model::Refined(pattern.captures(&text).map_or(String::new(), |c| c[1].to_string()))
        } else {
            Model::Shape(field.captures_iter(&text).map(|c| (c[1].to_string(), rust_type(&c[2]))).collect())
        };
        models.insert(ty, model);
    }
    models
}

fn ts_models() -> BTreeMap<String, Model> {
    let shape = Regex::new(r"(?s)export type (\w+) = \{\n(.*?)\n\}").unwrap();
    let field = Regex::new(r#""([^"]+)": (.+),"#).unwrap();
    let alias = Regex::new(r"export type (\w+) = (.+?);?\n").unwrap();
    let pattern = Regex::new(r"/(.*)/g\.test").unwrap();
    let dir = root().join("client/src/generated/model");
    assert!(dir.exists(), "run `npm ci` or `npm run generate` in client/ first, as `make test` does");
    let mut models = BTreeMap::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.file_name().unwrap() == "index.ts" {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        let (ty, model) = if let Some(c) = shape.captures(&text) {
            let fields = field.captures_iter(&c[2]).map(|f| (f[1].to_string(), ts_type(&f[2]))).collect();
            (c[1].to_string(), Model::Shape(fields))
        } else {
            let c = alias.captures(&text).unwrap();
            let parts: Vec<String> = c[2].split(" | ").map(|p| p.trim_matches('"').to_string()).collect();
            let model = match &c[2] {
                "string" => {
                    Model::Refined(pattern.captures(&text).map_or(String::new(), |p| p[1].to_string()))
                }
                "number" => Model::Refined(String::new()),
                body if body.starts_with('"') => Model::Enum(parts),
                _ => Model::Union(parts),
            };
            (c[1].to_string(), model)
        };
        models.insert(ty, model);
    }
    models
}

#[test]
fn the_typescript_models_have_the_same_fields_optionality_values_and_patterns_as_the_rust_ones() {
    let rust = rust_models();
    let ts = ts_models();
    let contract = fs::read_to_string(root().join("contract/session.ws")).unwrap();
    let declared = Regex::new(r"(?m)^(?:type|enum) ").unwrap().find_iter(&contract).count();
    assert_eq!(rust.len(), declared, "every model of session.ws is read");
    assert_eq!(rust.keys().collect::<Vec<_>>(), ts.keys().collect::<Vec<_>>());
    assert_eq!(rust["UserRole"], Model::Enum(vec!["USER".into()]));
    assert_eq!(rust["AssistantRole"], Model::Enum(vec!["ASSISTANT".into()]));
    assert_eq!(rust["Message"], Model::Union(vec!["AssistantMessage".into(), "UserMessage".into()]));
    assert!(matches!(&rust["MessageId"], Model::Refined(p) if p.starts_with("^[0-9a-f]{8}")));
    assert!(
        matches!(&rust["UserMessage"], Model::Shape(f) if f.len() == 7 && f[4] == ("mode".into(), "string?".into()))
    );
    let differ: Vec<_> = rust.iter().filter(|(name, model)| ts.get(*name) != Some(model)).collect();
    assert!(differ.is_empty(), "{differ:#?}\n{:#?}", differ.iter().map(|(n, _)| &ts[*n]).collect::<Vec<_>>());
}
