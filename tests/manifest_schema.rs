//! Anchor-manifest contract tests: the published JSON Schema.
//!
//! Purpose: bind `p_schema_published` by interpreting the checked-in
//! `schema/anchor-manifest.schema.json` — never a second copy of the field
//! lists — asserting accepted manifests pass and refused ones fail.
//!
//! Responsibilities: implement the draft-07 subset in use (`type`, `required`,
//! `properties`, `additionalProperties: false`, `items`, `minItems`, `enum`,
//! `oneOf`, `pattern`), resolve local `$ref` chains, and compare field sets
//! with the parser's.
//!
//! Rationale: publication is meaningful only if the document a producer reads
//! is the document these tests enforce.

mod common;

use common::*;
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;
use sunshine::manifest::Relation;

const SCHEMA_JSON: &str = include_str!("../schema/anchor-manifest.schema.json");
const DIGEST_PATTERN: &str = "^sha256:[0-9a-f]{64}$";

fn schema() -> Value { serde_json::from_str(SCHEMA_JSON).expect("published schema is JSON") }
fn golden_value() -> Value { serde_json::from_str(GOLDEN_MANIFEST).expect("golden manifest is JSON") }

/// A sealed manifest carrying one `supports` relation.
fn relations_value() -> Value {
    let mut sealed = manifest(vec![claim("a"), claim("b")]);
    let relation = Relation { relation_type: "supports".into(), from: "a".into(), to: "b".into() };
    sealed.relations = Some(vec![relation]);
    sealed.digest = sealed.computed_digest();
    serde_json::to_value(&sealed).expect("manifest serializes")
}

fn acceptance(value: &Value) -> Result<(), String> { validate(&schema(), value) }
fn rejection(value: &Value) -> String { validate(&schema(), value).expect_err("published schema must reject this document") }

/// Position of the golden claim carrying `state`, independent of claim order.
fn golden_evidence_index(state: &str) -> usize {
    let value = golden_value();
    value["claims"].as_array().expect("golden carries claims").iter()
        .position(|claim| claim["evidence_span"]["state"] == json!(state))
        .expect("golden carries both evidence variants")
}
fn definition_required(schema: &Value, definition: &str) -> BTreeSet<String> {
    let pointer = format!("/definitions/{definition}/required");
    schema.pointer(&pointer).and_then(Value::as_array)
        .unwrap_or_else(|| panic!("schema defines `required` for `{definition}`"))
        .iter().filter_map(Value::as_str).map(str::to_string).collect()
}
fn definition_properties(schema: &Value, definition: &str) -> BTreeSet<String> {
    let pointer = format!("/definitions/{definition}/properties");
    schema.pointer(&pointer).and_then(Value::as_object)
        .unwrap_or_else(|| panic!("schema defines `properties` for `{definition}`"))
        .keys().cloned().collect()
}

// === The published schema, interpreted =====================================

fn validate(schema: &Value, instance: &Value) -> Result<(), String> { validate_at(schema, schema, instance, "$") }

fn validate_at(root: &Value, schema: &Value, instance: &Value, path: &str) -> Result<(), String> {
    let schema = resolve_ref(root, schema)?;
    check_type(schema, instance, path)?;
    check_enum(schema, instance, path)?;
    check_one_of(root, schema, instance, path)?;
    check_object(root, schema, instance, path)?;
    check_array(root, schema, instance, path)?;
    check_pattern(schema, instance, path)
}

/// Resolve a local reference chain; a cycle is reported as a hop overflow.
fn resolve_ref<'a>(root: &'a Value, schema: &'a Value) -> Result<&'a Value, String> {
    const MAX_HOPS: usize = 8;
    let mut current = schema;
    for _ in 0..MAX_HOPS {
        let Some(reference) = current.get("$ref").and_then(Value::as_str) else {
            return Ok(current);
        };
        let pointer = reference
            .strip_prefix('#')
            .ok_or_else(|| format!("unsupported non-local $ref `{reference}`"))?;
        current = root
            .pointer(pointer)
            .ok_or_else(|| format!("unresolved $ref `{reference}`"))?;
    }
    if current.get("$ref").is_some() {
        return Err(format!("$ref chain exceeds {MAX_HOPS} hops (a reference cycle?)"));
    }
    Ok(current)
}

fn type_matches(kind: &str, instance: &Value) -> Option<bool> {
    let matched = match kind {
        "object" => instance.is_object(),
        "array" => instance.is_array(),
        "string" => instance.is_string(),
        "number" => instance.is_number(),
        "boolean" => instance.is_boolean(),
        "null" => instance.is_null(),
        _ => return None,
    };
    Some(matched)
}

fn check_type(schema: &Value, instance: &Value, path: &str) -> Result<(), String> {
    let Some(kind) = schema.get("type").and_then(Value::as_str) else {
        return Ok(());
    };
    match type_matches(kind, instance) {
        Some(true) => Ok(()),
        Some(false) => Err(format!("{path}: expected {kind}, found {instance}")),
        None => Err(format!("{path}: schema publishes unknown type `{kind}`")),
    }
}

fn check_enum(schema: &Value, instance: &Value, path: &str) -> Result<(), String> {
    let Some(allowed) = schema.get("enum").and_then(Value::as_array) else {
        return Ok(());
    };
    if allowed.iter().any(|candidate| candidate == instance) { return Ok(()); }
    Err(format!("{path}: {instance} is not one of {allowed:?}"))
}

fn check_one_of(root: &Value, schema: &Value, instance: &Value, path: &str) -> Result<(), String> {
    let Some(branches) = schema.get("oneOf").and_then(Value::as_array) else {
        return Ok(());
    };
    let failures: Vec<String> = branches
        .iter()
        .filter_map(|branch| validate_at(root, branch, instance, path).err())
        .collect();
    if failures.len() + 1 == branches.len() {
        return Ok(());
    }
    let first = failures.first().cloned().unwrap_or_default();
    Err(format!(
        "{path}: oneOf needs exactly one of {} shapes, {} matched; first failure: {first}",
        branches.len(),
        branches.len() - failures.len()
    ))
}

fn closed_object(schema: &Value) -> bool { matches!(schema.get("additionalProperties"), Some(Value::Bool(false))) }

fn check_object(root: &Value, schema: &Value, instance: &Value, path: &str) -> Result<(), String> {
    let Some(object) = instance.as_object() else {
        return Ok(());
    };
    let properties = schema.get("properties").and_then(Value::as_object);
    check_required(schema, object, path)?;
    for (key, value) in object {
        match properties.and_then(|properties| properties.get(key)) {
            Some(property) => validate_at(root, property, value, &format!("{path}.{key}"))?,
            None if closed_object(schema) => return Err(format!("{path}: unknown field `{key}`")),
            None => {}
        }
    }
    Ok(())
}

fn check_required(schema: &Value, object: &Map<String, Value>, path: &str) -> Result<(), String> {
    let Some(required) = schema.get("required").and_then(Value::as_array) else {
        return Ok(());
    };
    for name in required.iter().filter_map(Value::as_str) {
        if !object.contains_key(name) { return Err(format!("{path}: missing required field `{name}`")); }
    }
    Ok(())
}

fn check_array(root: &Value, schema: &Value, instance: &Value, path: &str) -> Result<(), String> {
    let Some(items) = instance.as_array() else {
        return Ok(());
    };
    check_items(root, schema, items, path)?;
    check_min_items(schema, items.len(), path)
}

fn check_items(root: &Value, schema: &Value, items: &[Value], path: &str) -> Result<(), String> {
    let Some(item_schema) = schema.get("items") else {
        return Ok(());
    };
    items.iter().enumerate().try_for_each(|(index, item)| {
        validate_at(root, item_schema, item, &format!("{path}[{index}]"))
    })
}

fn check_min_items(schema: &Value, found: usize, path: &str) -> Result<(), String> {
    let Some(minimum) = schema.get("minItems").and_then(Value::as_u64) else {
        return Ok(());
    };
    if (found as u64) < minimum {
        return Err(format!("{path}: needs at least {minimum} item(s), found {found}"));
    }
    Ok(())
}

fn check_pattern(schema: &Value, instance: &Value, path: &str) -> Result<(), String> {
    let Some(pattern) = schema.get("pattern").and_then(Value::as_str) else {
        return Ok(());
    };
    let Some(text) = instance.as_str() else {
        return Ok(());
    };
    match pattern {
        "\\S" if text.chars().any(|ch| !ch.is_whitespace()) => Ok(()),
        "\\S" => Err(format!("{path}: {text:?} is empty or whitespace-only")),
        DIGEST_PATTERN => check_digest(text, path),
        other => Err(format!("{path}: validator does not implement pattern `{other}`")),
    }
}

/// `sha256:` plus exactly 64 lowercase hex digits.
fn check_digest(text: &str, path: &str) -> Result<(), String> {
    let hex = text.strip_prefix("sha256:").unwrap_or("");
    let valid = hex.len() == 64
        && hex.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
    if valid {
        return Ok(());
    }
    Err(format!("{path}: {text:?} is not `sha256:` followed by 64 lowercase hex digits"))
}

// === Conformance ============================================================

#[test]
fn published_schema_validates_the_golden_manifest() {
    let golden = acceptance(&golden_value());
    assert!(golden.is_ok(), "golden manifest conforms: {golden:?}");
    let relations = acceptance(&relations_value());
    assert!(relations.is_ok(), "relations-bearing manifest conforms: {relations:?}");
}

#[test]
fn published_schema_rejects_unknown_field() {
    let mut manifest_level = golden_value();
    manifest_level["extra"] = json!(true);
    let at_manifest = rejection(&manifest_level);
    assert!(
        at_manifest.contains("$: unknown field `extra`"),
        "the refusal names the stray manifest field: {at_manifest}"
    );
    let mut claim_level = golden_value();
    let index = golden_evidence_index("present");
    claim_level["claims"][index]["extra"] = json!(true);
    let at_claim = rejection(&claim_level);
    assert!(
        at_claim.contains(&format!("$.claims[{index}]: unknown field `extra`")),
        "the refusal names the stray claim field: {at_claim}"
    );
}

#[test]
fn published_schema_rejects_missing_required_field() {
    let schema = schema();
    assert_eq!(
        definition_required(&schema, "claim"),
        definition_properties(&schema, "claim"),
        "every claim field is required"
    );
    for field in definition_required(&schema, "claim") {
        let mut value = golden_value();
        value["claims"][0].as_object_mut().expect("claim is an object").remove(&field);
        let refused = rejection(&value);
        assert!(
            refused.contains(&format!("missing required field `{field}`")),
            "the refusal names the removed field: {refused}"
        );
    }
}

#[test]
fn published_schema_rejects_unknown_schema_version() {
    let mut value = golden_value();
    value["schema_version"] = json!("9.9");
    let refused = rejection(&value);
    assert!(
        refused.contains("$.schema_version") && refused.contains("\"9.9\""),
        "the refusal names the unsupported version: {refused}"
    );
}

#[test]
fn published_schema_rejects_bad_evidence_span() {
    let mut present_with_reason = golden_value();
    let present = golden_evidence_index("present");
    present_with_reason["claims"][present]["evidence_span"]["reason"] = json!("not published");
    let present_refused = rejection(&present_with_reason);
    assert!(
        present_refused.contains(&format!("$.claims[{present}].evidence_span")),
        "the refusal flags the present span carrying a reason: {present_refused}"
    );
    let mut absent_with_text = golden_value();
    let absent = golden_evidence_index("absent");
    absent_with_text["claims"][absent]["evidence_span"]["text"] = json!("kept span");
    let absent_refused = rejection(&absent_with_text);
    assert!(
        absent_refused.contains(&format!("$.claims[{absent}].evidence_span")),
        "the refusal flags the absent span carrying text: {absent_refused}"
    );
}

#[test]
fn published_schema_rejects_coordinate_locator() {
    let mut value = golden_value();
    let index = golden_evidence_index("present");
    value["claims"][index]["locator"] =
        json!({ "scheme": "device", "selector": "page-1", "x": 12, "y": 34 });
    let refused = rejection(&value);
    assert!(
        refused.contains(&format!("$.claims[{index}].locator")),
        "the refusal flags the coordinate locator: {refused}"
    );
}

#[test]
fn published_schema_matches_parser_field_set() {
    let published = definition_properties(&schema(), "claim");
    let emitted_value = serde_json::to_value(claim("a")).expect("claim serializes");
    let emitted: BTreeSet<String> = emitted_value.as_object()
        .expect("claim serializes as an object").keys().cloned().collect();
    assert_eq!(published, emitted, "schema and parser field sets diverge");
}

#[test]
fn published_schema_requires_every_published_field() {
    let schema = schema();
    for definition in ["claim", "locator", "provenance", "relation"] {
        assert_eq!(
            definition_required(&schema, definition),
            definition_properties(&schema, definition),
            "every field of `{definition}` is required and none is unpublished"
        );
    }
    let branches = schema
        .pointer("/definitions/evidence_span/oneOf")
        .and_then(Value::as_array)
        .expect("evidence_span publishes its two shapes");
    for branch in branches {
        assert!(closed_object(branch), "every evidence shape closes its field set");
        let required = branch.get("required").and_then(Value::as_array)
            .expect("every evidence shape requires fields");
        assert!(
            required.iter().any(|field| field.as_str() == Some("state")),
            "every evidence shape requires `state`"
        );
    }
}

#[test]
fn published_schema_rejects_bad_digest() {
    let mut truncated = golden_value();
    truncated["digest"] = json!("sha256:abc");
    let refused = rejection(&truncated);
    assert!(refused.contains("$.digest"), "a truncated digest is refused: {refused}");
    let mut uppercase = golden_value();
    uppercase["digest"] = json!(format!("sha256:{}", "A".repeat(64)));
    let refused = rejection(&uppercase);
    assert!(refused.contains("$.digest"), "uppercase hex is refused: {refused}");
}

#[test]
fn validator_resolves_chained_refs_and_reports_cycles() {
    let chained: Value = serde_json::from_str(
        r##"{ "$ref": "#/definitions/a",
            "definitions": { "a": { "$ref": "#/definitions/b" }, "b": { "type": "string" } } }"##,
    )
    .expect("chained schema is JSON");
    let verdict = validate(&chained, &json!("text"));
    assert!(verdict.is_ok(), "a chained $ref resolves to its target: {verdict:?}");
    let cyclic: Value = serde_json::from_str(
        r##"{ "$ref": "#/definitions/a",
            "definitions": { "a": { "$ref": "#/definitions/a" } } }"##,
    )
    .expect("cyclic schema is JSON");
    let refused = validate(&cyclic, &json!("text")).expect_err("a cycle must be reported");
    assert!(
        refused.contains("exceeds 8 hops"),
        "the cycle is reported with a hop limit: {refused}"
    );
}

#[test]
fn published_schema_keeps_relations_optional() {
    let absent = acceptance(&golden_value());
    assert!(absent.is_ok(), "absent relations validates: {absent:?}");
    let mut unpublished_type = relations_value();
    unpublished_type["relations"][0]["type"] = json!("implies");
    let refused = rejection(&unpublished_type);
    assert!(
        refused.contains("$.relations[0].type") && refused.contains("implies"),
        "the refusal names the unpublished relation type: {refused}"
    );
}