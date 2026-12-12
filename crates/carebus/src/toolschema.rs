//! Validation of a tool call's arguments against the JSON-Schema subset the tool catalogue uses.
//!
//! The MCP server advertises each tool's `input_schema` in `tools/list`. This module checks a call's
//! `arguments` against that schema before the call is dispatched, so a malformed call is refused
//! locally with a field-named error instead of becoming a server-side JSON-RPC error.
//!
//! Supported keywords: `type` (`object`, `string`, `number`, `integer`, `boolean`, `array`, or a union
//! array of those), `required`, `properties` (recursively), `enum`, and `additionalProperties: false`.
//! Every other keyword is ignored, never an error: a schema this subset does not model accepts what
//! the server will judge.
//!
//! Some keywords change what is valid in a way this subset cannot model — `$ref`, `allOf`/`anyOf`/
//! `oneOf` (they can add properties a closed object would otherwise refuse), array `items`, and the
//! like. A schema anywhere in that position is treated as "cannot validate locally": the call is
//! sent and the server judges it. That is deliberate — never falsely refuse a valid call.

use std::fmt;

use serde_json::{Map, Value};

/// Keywords whose presence means this client cannot decide locally whether a value is valid.
const UNSUPPORTED: &[&str] = &[
    "$ref",
    "allOf",
    "anyOf",
    "oneOf",
    "not",
    "patternProperties",
    "propertyNames",
    "items",
    "prefixItems",
    "contains",
    "if",
    "then",
    "else",
    "dependentSchemas",
    "dependentRequired",
    "unevaluatedProperties",
    "unevaluatedItems",
];

/// A call whose arguments do not satisfy the tool's schema: which field, what was expected, what was sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaError {
    /// The offending field, dotted for a nested object (`customer.address.city`); `arguments` at the root.
    pub field: String,
    /// What the schema required there.
    pub expected: String,
    /// What the call actually sent.
    pub actual: String,
}

impl SchemaError {
    fn new(
        field: impl Into<String>,
        expected: impl Into<String>,
        actual: impl Into<String>,
    ) -> Self {
        Self {
            field: field.into(),
            expected: expected.into(),
            actual: actual.into(),
        }
    }
}

impl fmt::Display for SchemaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "`{}`: expected {}, got {}",
            self.field, self.expected, self.actual
        )
    }
}

impl std::error::Error for SchemaError {}

/// Validate `arguments` against `schema`. A schema that is not a JSON object (including `null`)
/// accepts everything: the tool carries no schema, so the server validates.
pub fn validate(schema: &Value, arguments: &Value) -> Result<(), SchemaError> {
    let Value::Object(schema) = schema else {
        return Ok(());
    };
    // A schema using a construct this subset does not model cannot be judged locally: send the
    // call and let the server decide, rather than false-refuse a valid one.
    if cannot_validate(schema) {
        return Ok(());
    }
    check(schema, arguments, "")
}

/// Whether `schema`, or any subschema it nests, uses a keyword this subset cannot model. Only
/// schema-bearing positions are followed, so a literal in `enum`/`default` is never mistaken for a
/// keyword.
fn cannot_validate(schema: &Map<String, Value>) -> bool {
    if schema.keys().any(|k| UNSUPPORTED.contains(&k.as_str())) {
        return true;
    }
    for key in ["properties", "definitions", "$defs"] {
        if let Some(Value::Object(map)) = schema.get(key)
            && map
                .values()
                .any(|v| v.as_object().is_some_and(cannot_validate))
        {
            return true;
        }
    }
    if let Some(Value::Object(sub)) = schema.get("additionalProperties")
        && cannot_validate(sub)
    {
        return true;
    }
    false
}

fn check(schema: &Map<String, Value>, value: &Value, path: &str) -> Result<(), SchemaError> {
    if let Some(Value::Array(allowed)) = schema.get("enum")
        && !allowed.iter().any(|a| a == value)
    {
        return Err(SchemaError::new(
            field_name(path),
            format!("one of {}", render_list(allowed)),
            render_value(value),
        ));
    }

    if let Some(declared) = schema.get("type")
        && !matches_type(value, declared)
    {
        return Err(SchemaError::new(
            field_name(path),
            render_type(declared),
            type_name(value),
        ));
    }

    let Value::Object(map) = value else {
        return Ok(());
    };

    if let Some(required) = schema.get("required").and_then(Value::as_array) {
        for name in required.iter().filter_map(Value::as_str) {
            if !map.contains_key(name) {
                return Err(SchemaError::new(
                    join(path, name),
                    "a required field",
                    "nothing (missing)",
                ));
            }
        }
    }

    let properties = schema.get("properties").and_then(Value::as_object);
    if let Some(properties) = properties {
        for (name, sub) in properties {
            if let (Some(v), Value::Object(sub)) = (map.get(name), sub) {
                check(sub, v, &join(path, name))?;
            }
        }
    }

    if schema.get("additionalProperties") == Some(&Value::Bool(false)) {
        for (name, value) in map {
            if !properties.is_some_and(|p| p.contains_key(name)) {
                return Err(SchemaError::new(
                    join(path, name),
                    "no such field (`additionalProperties: false`)",
                    render_value(value),
                ));
            }
        }
    }

    Ok(())
}

fn matches_type(value: &Value, declared: &Value) -> bool {
    match declared {
        Value::String(t) => matches_one_type(value, t),
        Value::Array(types) => {
            let names: Vec<&str> = types.iter().filter_map(Value::as_str).collect();
            names.is_empty() || names.iter().any(|t| matches_one_type(value, t))
        }
        // A type this subset does not understand constrains nothing.
        _ => true,
    }
}

fn matches_one_type(value: &Value, declared: &str) -> bool {
    match declared {
        "object" => value.is_object(),
        "string" => value.is_string(),
        "number" => value.is_number(),
        "integer" => {
            value.as_i64().is_some()
                || value.as_u64().is_some()
                || value
                    .as_f64()
                    .is_some_and(|f| f.is_finite() && f.fract() == 0.0)
        }
        "boolean" => value.is_boolean(),
        "array" => value.is_array(),
        "null" => value.is_null(),
        // An unknown type name is ignored, like any other keyword outside the subset.
        _ => true,
    }
}

fn type_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(n) => {
            if n.is_i64() || n.is_u64() {
                "integer"
            } else {
                "number"
            }
        }
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn render_type(declared: &Value) -> String {
    match declared {
        Value::String(t) => t.clone(),
        Value::Array(types) => types
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(" or "),
        _ => "a supported value".to_string(),
    }
}

fn render_list(allowed: &[Value]) -> String {
    allowed
        .iter()
        .map(render_value)
        .collect::<Vec<_>>()
        .join(", ")
}

fn render_value(value: &Value) -> String {
    let rendered = value.to_string();
    if rendered.chars().count() > 60 {
        let head: String = rendered.chars().take(57).collect();
        format!("{head}...")
    } else {
        rendered
    }
}

fn field_name(path: &str) -> String {
    if path.is_empty() {
        "arguments".to_string()
    } else {
        path.to_string()
    }
}

fn join(path: &str, name: &str) -> String {
    if path.is_empty() {
        name.to_string()
    } else {
        format!("{path}.{name}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn schema() -> Value {
        json!({
            "type": "object",
            "required": ["customer_id"],
            "properties": {
                "customer_id": {"type": "string"},
                "amount": {"type": "number"},
                "count": {"type": "integer"},
                "reason": {"enum": ["refund", "return"]},
                "address": {
                    "type": "object",
                    "required": ["city"],
                    "properties": {"city": {"type": "string"}}
                }
            },
            "additionalProperties": false
        })
    }

    #[test]
    fn accepts_a_valid_call() {
        let args = json!({
            "customer_id": "C-10482",
            "amount": 229.0,
            "count": 2,
            "reason": "refund",
            "address": {"city": "Utrecht"}
        });
        assert!(validate(&schema(), &args).is_ok());
    }

    #[test]
    fn refuses_a_wrong_type_naming_the_field() {
        let e = validate(&schema(), &json!({"customer_id": 42})).unwrap_err();
        assert_eq!(e.field, "customer_id");
        assert!(e.expected.contains("string"), "{e}");
        assert!(
            e.actual.contains("integer") || e.actual.contains("number"),
            "{e}"
        );
        // The refusal the model reads names the field and what was expected.
        assert!(e.to_string().contains("customer_id"), "{e}");
        assert!(e.to_string().contains("string"), "{e}");
    }

    #[test]
    fn refuses_a_missing_required_field() {
        let e = validate(&schema(), &json!({})).unwrap_err();
        assert_eq!(e.field, "customer_id");
        assert!(e.to_string().contains("required"), "{e}");
    }

    #[test]
    fn refuses_an_unknown_field_when_the_schema_is_closed() {
        let e = validate(&schema(), &json!({"customer_id": "C-1", "surprise": 1})).unwrap_err();
        assert_eq!(e.field, "surprise");
        assert!(e.to_string().contains("surprise"), "{e}");
        assert!(e.expected.contains("additionalProperties"), "{e}");
    }

    #[test]
    fn refuses_an_enum_value_outside_the_set_and_names_the_allowed_values() {
        let e = validate(
            &schema(),
            &json!({"customer_id": "C-1", "reason": "exchange"}),
        )
        .unwrap_err();
        assert_eq!(e.field, "reason");
        assert!(e.expected.contains("refund"), "{e}");
        assert!(e.expected.contains("return"), "{e}");
        assert!(e.actual.contains("exchange"), "{e}");
    }

    #[test]
    fn refuses_a_wrong_type_in_a_nested_object() {
        let e = validate(
            &schema(),
            &json!({"customer_id": "C-1", "address": {"city": 7}}),
        )
        .unwrap_err();
        assert_eq!(e.field, "address.city");
        assert!(e.expected.contains("string"), "{e}");
    }

    #[test]
    fn integer_accepts_whole_numbers_and_refuses_fractions() {
        let s = json!({"type": "object", "properties": {"n": {"type": "integer"}}});
        assert!(validate(&s, &json!({"n": 3})).is_ok());
        assert!(validate(&s, &json!({"n": 3.0})).is_ok());
        assert!(validate(&s, &json!({"n": 3.5})).is_err());
    }

    #[test]
    fn a_tool_without_a_schema_accepts_anything() {
        assert!(validate(&Value::Null, &json!({"anything": [1, 2, 3]})).is_ok());
        assert!(validate(&json!("not a schema"), &json!({})).is_ok());
    }

    #[test]
    fn unknown_keywords_are_ignored() {
        let s = json!({
            "type": "object",
            "properties": {"x": {"type": "string", "minLength": 100, "pattern": "^z$"}}
        });
        assert!(validate(&s, &json!({"x": "a"})).is_ok());
    }

    #[test]
    fn additional_properties_are_allowed_unless_the_schema_closes_them() {
        let s = json!({"type": "object", "properties": {"x": {"type": "string"}}});
        assert!(validate(&s, &json!({"x": "a", "y": 1})).is_ok());
    }

    #[test]
    fn unsupported_constructs_are_not_false_refused() {
        // `allOf` can add properties a closed object would otherwise refuse: the call is sent.
        let all_of = json!({
            "type": "object",
            "properties": {"a": {"type": "string"}},
            "additionalProperties": false,
            "allOf": [{"properties": {"b": {"type": "string"}}}]
        });
        assert!(validate(&all_of, &json!({"a": "x", "b": "y"})).is_ok());

        // A `$ref` property's target lives elsewhere: not judged locally.
        let reference = json!({"type": "object", "properties": {"a": {"$ref": "#/$defs/a"}}});
        assert!(validate(&reference, &json!({"a": {"anything": 1}})).is_ok());

        // Array `items` constraints are not modelled: a non-string element is not refused locally.
        let items = json!({
            "type": "object",
            "properties": {"ids": {"type": "array", "items": {"type": "string"}}}
        });
        assert!(validate(&items, &json!({"ids": [1, 2]})).is_ok());
    }
}
