//! Checks responses against `openapi.json`, with a checker for the JSON Schema subset it uses.

use chrono::DateTime;
use serde_json::Value;

use crate::api::{ApiResponse, OPENAPI_JSON};

fn openapi() -> Value {
    serde_json::from_str(OPENAPI_JSON).expect("openapi.json is JSON")
}

/// Follows a local `$ref` like `#/components/schemas/Verdict`.
fn resolve<'a>(doc: &'a Value, node: &'a Value) -> &'a Value {
    match node.get("$ref").and_then(Value::as_str) {
        Some(r) => {
            let pointer = r.strip_prefix('#').expect("local $ref");
            let target = doc
                .pointer(pointer)
                .unwrap_or_else(|| panic!("dangling $ref {r}"));
            resolve(doc, target)
        }
        None => node,
    }
}

fn type_matches(ty: &str, value: &Value) -> bool {
    match ty {
        "object" => value.is_object(),
        "array" => value.is_array(),
        "string" => value.is_string(),
        "number" => value.is_number(),
        "integer" => value.is_i64() || value.is_u64(),
        "boolean" => value.is_boolean(),
        "null" => value.is_null(),
        other => panic!("unsupported type {other}"),
    }
}

fn check(doc: &Value, schema: &Value, value: &Value, at: &str, errors: &mut Vec<String>) {
    let schema = resolve(doc, schema);
    if let Some(ty) = schema.get("type") {
        let types: Vec<&str> = match ty {
            Value::String(t) => vec![t.as_str()],
            Value::Array(ts) => ts.iter().map(|t| t.as_str().unwrap()).collect(),
            _ => panic!("bad type at {at}"),
        };
        if !types.iter().any(|t| type_matches(t, value)) {
            errors.push(format!("{at}: {value} is not {types:?}"));
            return;
        }
    }
    if let Some(options) = schema.get("anyOf").and_then(Value::as_array) {
        let matches = |option: &Value| {
            let mut found = Vec::new();
            check(doc, option, value, at, &mut found);
            found.is_empty()
        };
        if !options.iter().any(matches) {
            errors.push(format!("{at}: {value} matches no anyOf option"));
        }
    }
    if let Some(allowed) = schema.get("enum").and_then(Value::as_array) {
        if !allowed.contains(value) {
            errors.push(format!("{at}: {value} is not one of {allowed:?}"));
        }
    }
    if let Some(n) = value.as_f64() {
        if schema
            .get("minimum")
            .and_then(Value::as_f64)
            .is_some_and(|m| n < m)
        {
            errors.push(format!("{at}: {n} is below the minimum"));
        }
        if schema
            .get("maximum")
            .and_then(Value::as_f64)
            .is_some_and(|m| n > m)
        {
            errors.push(format!("{at}: {n} is above the maximum"));
        }
    }
    let format = schema.get("format").and_then(Value::as_str);
    if let (Some("date-time"), Some(s)) = (format, value.as_str()) {
        if DateTime::parse_from_rfc3339(s).is_err() {
            errors.push(format!("{at}: {s:?} is not a date-time"));
        }
    }
    if let Value::Object(object) = value {
        let properties = schema.get("properties").and_then(Value::as_object);
        let required = schema.get("required").and_then(Value::as_array);
        for name in required.into_iter().flatten() {
            if !object.contains_key(name.as_str().unwrap()) {
                errors.push(format!("{at}: missing {name}"));
            }
        }
        for (name, v) in object {
            match properties.and_then(|p| p.get(name)) {
                Some(s) => check(doc, s, v, &format!("{at}.{name}"), errors),
                None if schema.get("additionalProperties") == Some(&Value::Bool(false)) => {
                    errors.push(format!("{at}: undocumented property {name}"))
                }
                None => {}
            }
        }
    }
    if let (Value::Array(items), Some(max)) =
        (value, schema.get("maxItems").and_then(Value::as_u64))
    {
        if items.len() as u64 > max {
            errors.push(format!(
                "{at}: {} items, at most {max} allowed",
                items.len()
            ));
        }
    }
    if let (Value::Array(items), Some(item_schema)) = (value, schema.get("items")) {
        for (i, item) in items.iter().enumerate() {
            check(doc, item_schema, item, &format!("{at}[{i}]"), errors);
        }
    }
}

/// Asserts that `value` is valid against the schema at `pointer`, e.g. `/components/schemas/Error`.
pub fn assert_valid(pointer: &str, value: &Value) {
    let doc = openapi();
    let schema = doc.pointer(pointer).expect("schema exists");
    let mut errors = Vec::new();
    check(&doc, schema, value, "$", &mut errors);
    assert!(errors.is_empty(), "{pointer}: {errors:#?}");
}

/// Asserts that `r` is what `openapi.json` documents for `GET path` with its status:
/// the media type, the documented headers, and the body schema.
pub fn assert_documented(path: &str, r: &ApiResponse) {
    let doc = openapi();
    let responses = &doc["paths"][path]["get"]["responses"];
    let spec = responses
        .get(r.status.to_string())
        .unwrap_or_else(|| panic!("{path} does not document HTTP {}", r.status));
    let spec = resolve(&doc, spec);
    let (media, content) = spec["content"]
        .as_object()
        .and_then(|c| c.iter().next())
        .expect("documented content");
    let content_type = r.header("Content-Type").unwrap();
    assert!(
        content_type.starts_with(media.as_str()),
        "{path} {}: {content_type} is not {media}",
        r.status
    );
    let headers = spec.get("headers").and_then(Value::as_object);
    for header in headers.into_iter().flatten().map(|(name, _)| name) {
        assert!(
            r.header(header).is_some(),
            "{path} {}: documented header {header} is missing",
            r.status
        );
    }
    if media == "application/json" {
        let body: Value = serde_json::from_str(&r.body).unwrap();
        let mut errors = Vec::new();
        check(&doc, &content["schema"], &body, "$", &mut errors);
        assert!(errors.is_empty(), "{path} {}: {errors:#?}", r.status);
    }
}

#[test]
fn every_ref_in_openapi_resolves() {
    fn walk(doc: &Value, node: &Value) {
        match node {
            Value::Object(o) => {
                if o.contains_key("$ref") {
                    resolve(doc, node);
                }
                o.values().for_each(|v| walk(doc, v));
            }
            Value::Array(a) => a.iter().for_each(|v| walk(doc, v)),
            _ => {}
        }
    }
    let doc = openapi();
    walk(&doc, &doc);
}

#[test]
fn the_documented_verdict_example_is_valid() {
    let doc = openapi();
    assert_valid(
        "/components/schemas/Verdict",
        &doc["components"]["schemas"]["Verdict"]["example"],
    );
}

#[test]
fn the_checker_catches_mismatches() {
    let doc = openapi();
    let verdict = &doc["components"]["schemas"]["Verdict"];
    let mut bad = verdict["example"].clone();
    bad["verdict"] = "maybe".into();
    bad["confidence"] = 1.5.into();
    bad["melt_by"] = "tomorrow".into();
    bad["extra"] = true.into();
    bad.as_object_mut().unwrap().remove("reason");
    let mut errors = Vec::new();
    check(&doc, verdict, &bad, "$", &mut errors);
    assert_eq!(errors.len(), 5, "{errors:#?}");
}
