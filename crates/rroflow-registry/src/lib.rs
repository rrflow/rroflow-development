//! The settings registry: every setting an admin changes in the panel, described once.
//!
//! A [`Registry`] is a list of [`Group`]s of [`Definition`]s. The server builds its settings API
//! from it and the console builds its settings screen from that API, so a setting declared here
//! appears in the panel with its type, range, default and recommendations, and nothing else needs
//! to know its numbers.
//!
//! Stored values are a JSON document. [`Registry::resolve`] turns a document into a [`Snapshot`],
//! which says for every setting the value in use and why: saved, the default, a stored value the
//! registry no longer accepts, or unavailable because something it needs is not set up. Nothing
//! falls back silently.
//!
//! This crate has no I/O and depends on no other workspace crate.
mod resolve;
#[cfg(test)]
mod tests;

pub use resolve::{Entry, Snapshot, State};
use serde::Serialize;
use serde_json::{Map, Value, json};

/// A value offered as a one-click choice next to the input.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Preset {
    pub value: i64,
    pub label: &'static str,
    pub recommended: bool,
}

/// Shorthand for declaring presets in a `const`.
pub const fn preset(value: i64, label: &'static str, recommended: bool) -> Preset {
    Preset {
        value,
        label,
        recommended,
    }
}

/// What kind of value a setting holds, with its bounds and default.
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Kind {
    /// A whole number in `min..=max`. `unit` names what is counted, such as "sessions".
    Integer {
        min: i64,
        max: i64,
        default: i64,
        unit: &'static str,
        presets: &'static [Preset],
    },
    /// A length of time, stored as whole seconds in `min..=max`.
    Duration {
        min: i64,
        max: i64,
        default: i64,
        presets: &'static [Preset],
    },
    /// On or off.
    Boolean { default: bool },
}

impl Kind {
    fn default_value(&self) -> Value {
        match *self {
            Self::Integer { default, .. } | Self::Duration { default, .. } => json!(default),
            Self::Boolean { default } => json!(default),
        }
    }
}

/// When a saved change takes effect. The console shows a restart marker for `AfterRestart`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Applies {
    Now,
    AfterRestart,
}

/// Something a setting needs before it can be on, such as email delivery for open signup.
///
/// While it is not met the setting resolves to off and the console says why. Only on/off
/// settings may declare one, which [`Registry::check`] enforces.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Requirement {
    /// A name the server reports as met or not, such as `email_delivery`.
    pub id: &'static str,
    /// Shown while it is not met.
    pub unmet: &'static str,
}

#[derive(Debug, Serialize)]
pub struct Definition {
    pub key: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    #[serde(flatten)]
    pub kind: Kind,
    pub applies: Applies,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requires: Option<Requirement>,
}

impl Definition {
    /// The stored form of `value` if this setting accepts it, otherwise why not.
    pub fn accept(&self, value: &Value) -> Result<Value, String> {
        match self.kind {
            Kind::Integer { min, max, .. } | Kind::Duration { min, max, .. } => {
                let number = value
                    .as_i64()
                    .ok_or_else(|| format!("{} must be a whole number.", self.label))?;
                if !(min..=max).contains(&number) {
                    return Err(match self.kind {
                        Kind::Duration { .. } => format!(
                            "{} must be between {} and {}.",
                            self.label,
                            describe_seconds(min),
                            describe_seconds(max)
                        ),
                        _ => format!("{} must be between {min} and {max}.", self.label),
                    });
                }
                Ok(json!(number))
            }
            Kind::Boolean { .. } => value
                .as_bool()
                .map(Value::Bool)
                .ok_or_else(|| format!("{} must be on or off.", self.label)),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Group {
    pub id: &'static str,
    pub label: &'static str,
    pub settings: &'static [Definition],
}

/// A refused change: which setting, and a sentence the console can show as is.
#[derive(Debug, PartialEq, Eq)]
pub struct Refusal {
    pub key: String,
    pub message: String,
}

/// The value before and after one saved change, for the audit log.
#[derive(Debug, PartialEq, Serialize)]
pub struct Change {
    pub from: Value,
    pub to: Value,
}

#[derive(Clone, Copy, Debug)]
pub struct Registry(pub &'static [Group]);

impl Registry {
    pub fn groups(&self) -> &'static [Group] {
        self.0
    }

    pub fn definitions(&self) -> impl Iterator<Item = &'static Definition> {
        self.0.iter().flat_map(|group| group.settings)
    }

    pub fn definition(&self, key: &str) -> Option<&'static Definition> {
        self.definitions().find(|setting| setting.key == key)
    }

    /// The lowest and highest recommended presets of a number or duration setting.
    pub fn recommended_range(&self, key: &str) -> Option<(i64, i64)> {
        let presets = match self.definition(key)?.kind {
            Kind::Integer { presets, .. } | Kind::Duration { presets, .. } => presets,
            Kind::Boolean { .. } => return None,
        };
        let values = presets.iter().filter(|p| p.recommended).map(|p| p.value);
        let (low, high) = values.fold((i64::MAX, i64::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
        (low <= high).then_some((low, high))
    }

    /// Validates every change, then writes them into `document`.
    ///
    /// Nothing is written unless every change is accepted. Returns the changes that differ from
    /// what was stored, for the audit log.
    pub fn apply(
        &self,
        document: &mut Map<String, Value>,
        changes: &Map<String, Value>,
    ) -> Result<Map<String, Value>, Refusal> {
        let mut accepted = Vec::with_capacity(changes.len());
        for (key, value) in changes {
            let setting = self.definition(key).ok_or_else(|| Refusal {
                key: key.clone(),
                message: format!("Unknown setting {key}."),
            })?;
            let stored = setting.accept(value).map_err(|message| Refusal {
                key: key.clone(),
                message,
            })?;
            accepted.push((setting, stored));
        }
        let mut changed = Map::new();
        for (setting, to) in accepted {
            let from = document
                .get(setting.key)
                .and_then(|value| setting.accept(value).ok())
                .unwrap_or_else(|| setting.kind.default_value());
            if from != to {
                changed.insert(
                    setting.key.into(),
                    json!(Change {
                        from,
                        to: to.clone()
                    }),
                );
            }
            document.insert(setting.key.into(), to);
        }
        Ok(changed)
    }

    /// Faults in the declarations themselves. Every consumer runs this in its tests.
    pub fn check(&self) -> Vec<String> {
        let mut faults = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        for setting in self.definitions() {
            let key = setting.key;
            if !seen.insert(key) {
                faults.push(format!("{key} is declared twice"));
            }
            if key.is_empty() || !key.bytes().all(|b| b.is_ascii_lowercase() || b == b'_') {
                faults.push(format!(
                    "{key} must be lowercase words joined by underscores"
                ));
            }
            match setting.kind {
                Kind::Integer {
                    min,
                    max,
                    default,
                    presets,
                    ..
                }
                | Kind::Duration {
                    min,
                    max,
                    default,
                    presets,
                } => {
                    if !(min..=max).contains(&default) {
                        faults.push(format!("{key} has a default outside its range"));
                    }
                    if let Some(p) = presets.iter().find(|p| !(min..=max).contains(&p.value)) {
                        faults.push(format!("{key} offers {} outside its range", p.value));
                    }
                }
                Kind::Boolean { .. } => {}
            }
            if setting.requires.is_some() && !matches!(setting.kind, Kind::Boolean { .. }) {
                faults.push(format!("{key} declares a requirement but is not on or off"));
            }
        }
        faults
    }
}

/// A length of time in the largest whole unit, such as "30 minutes" or "1 day".
pub fn describe_seconds(seconds: i64) -> String {
    const UNITS: [(i64, &str); 4] = [
        (86400, "day"),
        (3600, "hour"),
        (60, "minute"),
        (1, "second"),
    ];
    let (size, name) = UNITS
        .into_iter()
        .find(|(size, _)| seconds != 0 && seconds % size == 0)
        .unwrap_or((1, "second"));
    let count = seconds / size;
    format!("{count} {name}{}", if count == 1 { "" } else { "s" })
}
