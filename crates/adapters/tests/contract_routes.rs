//! The routes name their paths and methods by hand, next to the ones Wirespec generates from `contract/session.ws`:
//! each endpoint of the contract is served at its method and path, and nothing else is.

use std::collections::BTreeSet;
use std::path::Path;

use pa_adapters::inbound::http;
use regex::Regex;
use topcoat::router::{Methods, Router};

/// A path without the names of its parameters: they do not reach the wire.
fn shape(path: &str) -> String {
    Regex::new(r"\{[^}]*\}").unwrap().replace_all(path, "{}").into_owned()
}

fn contracted() -> BTreeSet<(String, String)> {
    let endpoints = Path::new(env!("CARGO_MANIFEST_DIR")).join("../contract/src/generated/endpoint");
    let template = Regex::new(r#"fn path_template\(&self\) -> &'static str \{ "([^"]*)" \}"#).unwrap();
    let method = Regex::new(r"fn method\(&self\) -> Method \{ Method::(\w+) \}").unwrap();
    std::fs::read_dir(endpoints)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| !path.ends_with("mod.rs"))
        .map(|path| {
            let code = std::fs::read_to_string(&path).unwrap();
            let first =
                |pattern: &Regex| pattern.captures(&code).expect("a generated endpoint")[1].to_string();
            (first(&method), shape(&first(&template)))
        })
        .collect()
}

#[test]
fn each_endpoint_of_the_contract_is_routed_at_its_method_and_path_and_nothing_else_is() {
    let router = http::routes(Router::builder()).build();
    let mut routed = BTreeSet::new();
    for route in router.routes() {
        let Methods::Only(methods) = route.methods() else {
            panic!("{} takes any method", route.path().as_str())
        };
        routed.extend(methods.iter().map(|method| (method.to_string(), shape(route.path().as_str()))));
    }

    let contracted = contracted();
    assert!(!contracted.is_empty());
    assert_eq!(routed.difference(&contracted).next(), None, "routed, not in the contract");
    assert_eq!(contracted.difference(&routed).next(), None, "in the contract, not routed");
}
