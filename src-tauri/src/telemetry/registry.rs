//! The telemetry registry at runtime: what may leave, checked at the last step.
//!
//! `src-tauri/telemetry-events.toml` is the one hand-edited list of every event
//! and every property Atlas may send; `bun run telemetry:gen` writes it out as
//! [`EVENTS`] below. [`TelemetryClient`](super::TelemetryClient) runs every
//! event through [`conform`] before the common properties are added, so a
//! property nobody declared — a new field added to a `json!` in passing, a path
//! that slipped into a payload — is dropped rather than sent. Debug builds also
//! assert, so the mistake is seen where it was made; release builds only drop.
//!
//! `tests/telemetry-registry.test.ts` holds the other direction: every event
//! named in the code is in the registry, and every one in the registry is sent.

use serde_json::Value;

include!("events.gen.rs");

/// Which side sends an event. A `ui` event reaches PostHog through
/// `telemetry_track`, which refuses anything else; a `posthog-js` one is the
/// renderer's crash reporter and never passes through here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sender {
    Rust,
    Ui,
    PosthogJs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PropertyType {
    String,
    Boolean,
    Integer,
    Number,
    StringList,
    CountMap,
    Object,
}

#[derive(Debug)]
pub(crate) struct EventDef {
    pub name: &'static str,
    pub sender: Sender,
    pub properties: &'static [PropertyDef],
}

#[derive(Debug)]
pub(crate) struct PropertyDef {
    pub name: &'static str,
    pub ty: PropertyType,
    /// When non-empty, the only values a string (or a string list's items) may hold.
    pub values: &'static [&'static str],
    #[allow(dead_code)] // documented in the registry; read by the generator's docs, not here
    pub optional: bool,
}

pub(crate) fn find(name: &str) -> Option<&'static EventDef> {
    EVENTS.iter().find(|event| event.name == name)
}

/// Strip everything from `properties` that `event` does not declare, and every
/// declared property whose value is the wrong type or outside its values.
/// Returns what was dropped and why; empty means the payload was already right.
/// A `null` is dropped silently: `json!` writes an absent `Option` as one.
pub(crate) fn conform(event: &EventDef, properties: &mut Value) -> Vec<String> {
    let Value::Object(map) = properties else {
        *properties = Value::Object(Default::default());
        return vec![format!("{}: properties were not an object", event.name)];
    };
    let mut problems = Vec::new();
    map.retain(|key, value| {
        if value.is_null() {
            return false;
        }
        let Some(def) = event.properties.iter().find(|p| p.name == key) else {
            problems.push(format!("{}.{key}: not in the registry", event.name));
            return false;
        };
        match check(def, value) {
            Ok(()) => true,
            Err(why) => {
                problems.push(format!("{}.{key}: {why}", event.name));
                false
            }
        }
    });
    problems
}

fn check(def: &PropertyDef, value: &Value) -> Result<(), String> {
    let allowed = |s: &str| def.values.is_empty() || def.values.contains(&s);
    let ok = match def.ty {
        PropertyType::String => match value.as_str() {
            Some(s) if !allowed(s) => return Err(format!("`{s}` is not one of its values")),
            Some(_) => true,
            None => false,
        },
        PropertyType::Boolean => value.is_boolean(),
        PropertyType::Integer => value.is_i64() || value.is_u64(),
        PropertyType::Number => value.is_number(),
        PropertyType::StringList => match value.as_array() {
            Some(items) => {
                for item in items {
                    match item.as_str() {
                        Some(s) if !allowed(s) => {
                            return Err(format!("`{s}` is not one of its values"))
                        }
                        Some(_) => {}
                        None => return Err("a list item is not a string".into()),
                    }
                }
                true
            }
            None => false,
        },
        PropertyType::CountMap => value
            .as_object()
            .is_some_and(|m| m.values().all(|v| v.is_u64() || v.is_i64())),
        PropertyType::Object => value.is_object(),
    };
    if ok {
        Ok(())
    } else {
        Err(format!("expected {:?}, got {value}", def.ty))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn every_event_name_is_unique() {
        let mut names: Vec<_> = EVENTS.iter().map(|e| e.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), EVENTS.len());
    }

    #[test]
    fn a_declared_payload_passes_untouched() {
        let def = find("auth_sign_in_failed").unwrap();
        let mut props = json!({ "reason": "denied" });
        assert!(conform(def, &mut props).is_empty());
        assert_eq!(props, json!({ "reason": "denied" }));
    }

    #[test]
    fn an_undeclared_property_is_dropped() {
        let def = find("auth_sign_in_failed").unwrap();
        let mut props = json!({ "reason": "denied", "path": "/Users/someone/secret" });
        let problems = conform(def, &mut props);
        assert_eq!(props, json!({ "reason": "denied" }));
        assert_eq!(problems.len(), 1, "{problems:?}");
    }

    #[test]
    fn a_value_outside_its_values_or_of_the_wrong_type_is_dropped() {
        let def = find("auth_sign_in_failed").unwrap();
        let mut props = json!({ "reason": "the transport said no" });
        assert_eq!(conform(def, &mut props).len(), 1);
        assert_eq!(props, json!({}));

        let def = find("auth_signed_in").unwrap();
        let mut props = json!({ "org_count": "three", "has_active_org": true });
        assert_eq!(conform(def, &mut props).len(), 1);
        assert_eq!(props, json!({ "has_active_org": true }));
    }

    #[test]
    fn nulls_are_dropped_without_complaint() {
        let def = find("agent_turn_completed").unwrap();
        let mut props = json!({ "stop_reason": null, "outcome": "finished" });
        assert!(conform(def, &mut props).is_empty());
        assert_eq!(props, json!({ "outcome": "finished" }));
    }

    #[test]
    fn list_and_map_shapes_are_checked() {
        let def = find("agent_turn_completed").unwrap();
        let mut props = json!({
            "tool_names": ["read", "mcp"],
            "file_extensions": { "rs": 2 },
            "tool_kinds": { "read": "lots" },
        });
        assert_eq!(conform(def, &mut props).len(), 1);
        assert!(props.get("tool_kinds").is_none());
        assert!(props.get("tool_names").is_some());
    }
}
