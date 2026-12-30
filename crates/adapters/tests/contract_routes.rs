//! Each endpoint of `contract/session.ws` is served at its method and path, and nothing else is. The routes take both
//! from the code Wirespec generates, so this finds the endpoint that is not registered. The one path written by hand is
//! the reply stream's.

use std::collections::BTreeSet;

use pa_adapters::inbound::http;
use regex::Regex;
use topcoat::router::{Methods, Router};

/// A path without the names of its parameters: they do not reach the wire.
fn shape(path: &str) -> String {
    Regex::new(r"\{[^}]*\}").unwrap().replace_all(path, "{}").into_owned()
}

fn contracted() -> BTreeSet<(String, String)> {
    let contract = include_str!("../../../contract/session.ws");
    let endpoint = Regex::new(r"(?m)^endpoint \w+ (\w+) (?:\S+ )?(/(?:\{[^}]*\}|[^\s{])*)").unwrap();
    endpoint.captures_iter(contract).map(|found| (found[1].to_string(), shape(&found[2]))).collect()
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
