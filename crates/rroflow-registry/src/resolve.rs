//! Turning a stored document into the values a request runs with.
use crate::{Definition, Kind, Registry};
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// Why a setting has the value it has.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum State {
    /// Nothing is saved, so the default applies.
    Default,
    /// An admin saved this value.
    Saved,
    /// A saved value this release no longer accepts, for example after its range narrowed. The
    /// default applies, and the console shows the stored value and the reason until an admin
    /// saves a new one.
    Rejected { stored: Value, reason: String },
    /// Something this setting needs is not set up, so it is off whatever was saved.
    Unavailable { reason: &'static str },
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Entry {
    pub value: Value,
    #[serde(flatten)]
    pub state: State,
}

/// Every setting's value at one revision. A request resolves one snapshot and reads every
/// setting from it, so it never mixes two revisions.
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub revision: i64,
    entries: BTreeMap<&'static str, Entry>,
    registry: Registry,
}

impl Registry {
    /// Resolves `document` at `revision`. `met` reports whether a requirement such as
    /// `email_delivery` is set up.
    pub fn resolve(
        &self,
        document: &Map<String, Value>,
        revision: i64,
        met: impl Fn(&str) -> bool,
    ) -> Snapshot {
        let entries = self
            .definitions()
            .map(|setting| (setting.key, entry(setting, document.get(setting.key), &met)))
            .collect();
        Snapshot {
            revision,
            entries,
            registry: *self,
        }
    }
}

fn entry(setting: &Definition, stored: Option<&Value>, met: &impl Fn(&str) -> bool) -> Entry {
    if let Some(requirement) = setting.requires
        && !met(requirement.id)
    {
        return Entry {
            value: json!(false),
            state: State::Unavailable {
                reason: requirement.unmet,
            },
        };
    }
    let default = setting.kind.default_value();
    match stored {
        None => Entry {
            value: default,
            state: State::Default,
        },
        Some(stored) => match setting.accept(stored) {
            Ok(value) => Entry {
                value,
                state: State::Saved,
            },
            Err(reason) => Entry {
                value: default,
                state: State::Rejected {
                    stored: stored.clone(),
                    reason,
                },
            },
        },
    }
}

/// Asked for a setting the registry does not declare, or as the wrong kind.
#[derive(Debug, PartialEq, Eq)]
pub struct Undeclared(pub String);

impl std::fmt::Display for Undeclared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "setting {} is not declared with that kind", self.0)
    }
}

impl std::error::Error for Undeclared {}

impl Snapshot {
    pub fn entry(&self, key: &str) -> Option<&Entry> {
        self.entries.get(key)
    }

    fn typed<T>(
        &self,
        key: &str,
        kind: impl Fn(&Kind) -> bool,
        read: impl Fn(&Value) -> Option<T>,
    ) -> Result<T, Undeclared> {
        let undeclared = || Undeclared(key.to_string());
        let setting = self.registry.definition(key).ok_or_else(undeclared)?;
        if !kind(&setting.kind) {
            return Err(undeclared());
        }
        self.entries
            .get(key)
            .and_then(|entry| read(&entry.value))
            .ok_or_else(undeclared)
    }

    pub fn integer(&self, key: &str) -> Result<i64, Undeclared> {
        self.typed(key, |k| matches!(k, Kind::Integer { .. }), Value::as_i64)
    }

    pub fn seconds(&self, key: &str) -> Result<i64, Undeclared> {
        self.typed(key, |k| matches!(k, Kind::Duration { .. }), Value::as_i64)
    }

    pub fn boolean(&self, key: &str) -> Result<bool, Undeclared> {
        self.typed(key, |k| matches!(k, Kind::Boolean { .. }), Value::as_bool)
    }

    /// The registry with every value and its state, which the console renders as is.
    pub fn view(&self) -> Value {
        let groups: Vec<Value> = self
            .registry
            .groups()
            .iter()
            .map(|group| {
                let settings: Vec<Value> = group
                    .settings
                    .iter()
                    .map(|setting| {
                        let mut item = json!(setting);
                        if let (Some(object), Some(entry)) =
                            (item.as_object_mut(), self.entries.get(setting.key))
                            && let Value::Object(resolved) = json!(entry)
                        {
                            object.extend(resolved);
                        }
                        item
                    })
                    .collect();
                json!({"id": group.id, "label": group.label, "settings": settings})
            })
            .collect();
        json!({"revision": self.revision, "groups": groups})
    }
}
