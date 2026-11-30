use super::*;

const COUNT: &str = "count";
const WAIT: &str = "wait";
const OPEN: &str = "open";

const GROUPS: &[Group] = &[Group {
    id: "fixture",
    label: "Fixture",
    settings: &[
        Definition {
            key: COUNT,
            label: "Count",
            help: "",
            kind: Kind::Integer {
                min: 1,
                max: 10,
                default: 3,
                unit: "items",
                presets: &[
                    preset(3, "3", false),
                    preset(8, "8", true),
                    preset(10, "10", true),
                ],
            },
            applies: Applies::Now,
            requires: None,
        },
        Definition {
            key: WAIT,
            label: "Wait",
            help: "",
            kind: Kind::Duration {
                min: 60,
                max: 86400,
                default: 3600,
                presets: &[],
            },
            applies: Applies::AfterRestart,
            requires: None,
        },
        Definition {
            key: OPEN,
            label: "Open",
            help: "",
            kind: Kind::Boolean { default: false },
            applies: Applies::Now,
            requires: Some(Requirement {
                id: "mail",
                unmet: "Set up mail first.",
            }),
        },
    ],
}];
const REGISTRY: Registry = Registry(GROUPS);

fn document(value: Value) -> Map<String, Value> {
    value.as_object().unwrap().clone()
}

#[test]
fn the_fixture_registry_is_consistent() {
    assert!(REGISTRY.check().is_empty(), "{:?}", REGISTRY.check());
    assert_eq!(REGISTRY.recommended_range(COUNT), Some((8, 10)));
    assert_eq!(REGISTRY.recommended_range(WAIT), None);
    assert_eq!(REGISTRY.recommended_range(OPEN), None);
}

#[test]
fn check_reports_faulty_declarations() {
    const BAD: &[Group] = &[Group {
        id: "bad",
        label: "Bad",
        settings: &[
            Definition {
                key: "Bad-Key",
                label: "",
                help: "",
                kind: Kind::Integer {
                    min: 5,
                    max: 1,
                    default: 0,
                    unit: "",
                    presets: &[preset(9, "9", false)],
                },
                applies: Applies::Now,
                requires: Some(Requirement { id: "x", unmet: "" }),
            },
            Definition {
                key: "Bad-Key",
                label: "",
                help: "",
                kind: Kind::Boolean { default: true },
                applies: Applies::Now,
                requires: None,
            },
        ],
    }];
    let faults = Registry(BAD).check();
    for expected in [
        "declared twice",
        "lowercase words",
        "default outside",
        "offers 9",
        "not on or off",
    ] {
        assert!(
            faults.iter().any(|f| f.contains(expected)),
            "{expected}: {faults:?}"
        );
    }
}

#[test]
fn an_empty_document_resolves_to_the_defaults() {
    let snapshot = REGISTRY.resolve(&Map::new(), 0, |_| true);
    assert_eq!(snapshot.integer(COUNT), Ok(3));
    assert_eq!(snapshot.seconds(WAIT), Ok(3600));
    assert_eq!(snapshot.boolean(OPEN), Ok(false));
    assert_eq!(snapshot.entry(COUNT).unwrap().state, State::Default);
}

#[test]
fn a_saved_value_out_of_range_is_reported_not_hidden() {
    let stored = document(json!({COUNT: 42, WAIT: "soon"}));
    let snapshot = REGISTRY.resolve(&stored, 7, |_| true);
    assert_eq!(snapshot.revision, 7);
    assert_eq!(snapshot.integer(COUNT), Ok(3));
    let State::Rejected { stored, reason } = &snapshot.entry(COUNT).unwrap().state else {
        panic!("expected a rejection");
    };
    assert_eq!(stored, &json!(42));
    assert_eq!(reason, "Count must be between 1 and 10.");
    let State::Rejected { reason, .. } = &snapshot.entry(WAIT).unwrap().state else {
        panic!("expected a rejection");
    };
    assert_eq!(reason, "Wait must be a whole number.");
}

#[test]
fn a_setting_whose_requirement_is_unmet_is_off_and_says_why() {
    let stored = document(json!({OPEN: true}));
    assert_eq!(
        REGISTRY.resolve(&stored, 1, |_| true).boolean(OPEN),
        Ok(true)
    );
    let snapshot = REGISTRY.resolve(&stored, 1, |id| id != "mail");
    assert_eq!(snapshot.boolean(OPEN), Ok(false));
    assert_eq!(
        snapshot.entry(OPEN).unwrap().state,
        State::Unavailable {
            reason: "Set up mail first."
        }
    );
}

#[test]
fn reading_a_setting_as_the_wrong_kind_or_unknown_is_an_error() {
    let snapshot = REGISTRY.resolve(&Map::new(), 0, |_| true);
    assert!(snapshot.boolean(COUNT).is_err());
    assert!(snapshot.integer(WAIT).is_err());
    assert!(snapshot.integer("nonsense").is_err());
}

#[test]
fn apply_writes_nothing_unless_every_change_is_accepted() {
    let mut stored = document(json!({COUNT: 5}));
    let refused = REGISTRY
        .apply(&mut stored, &document(json!({COUNT: 6, WAIT: 1})))
        .unwrap_err();
    assert_eq!(refused.key, WAIT);
    assert_eq!(refused.message, "Wait must be between 1 minute and 1 day.");
    assert_eq!(stored, document(json!({COUNT: 5})));

    let unknown = REGISTRY
        .apply(&mut stored, &document(json!({"nonsense": 1})))
        .unwrap_err();
    assert_eq!(unknown.message, "Unknown setting nonsense.");

    let changed = REGISTRY
        .apply(
            &mut stored,
            &document(json!({COUNT: 5, WAIT: 7200, OPEN: true})),
        )
        .unwrap();
    assert_eq!(
        Value::Object(changed),
        json!({WAIT: {"from": 3600, "to": 7200}, OPEN: {"from": false, "to": true}})
    );
    assert_eq!(stored, document(json!({COUNT: 5, WAIT: 7200, OPEN: true})));
}

#[test]
fn booleans_refuse_numbers_and_numbers_refuse_text() {
    let mut stored = Map::new();
    assert!(
        REGISTRY
            .apply(&mut stored, &document(json!({OPEN: 1})))
            .is_err()
    );
    assert!(
        REGISTRY
            .apply(&mut stored, &document(json!({COUNT: "4"})))
            .is_err()
    );
    assert!(
        REGISTRY
            .apply(&mut stored, &document(json!({COUNT: 4.5})))
            .is_err()
    );
}

#[test]
fn the_view_carries_definition_value_and_state_together() {
    let stored = document(json!({COUNT: 99, OPEN: true}));
    let view = REGISTRY.resolve(&stored, 4, |_| false).view();
    assert_eq!(view["revision"], 4);
    let settings = &view["groups"][0]["settings"];
    assert_eq!(settings[0]["kind"], "integer");
    assert_eq!(settings[0]["unit"], "items");
    assert_eq!(settings[0]["value"], 3);
    assert_eq!(settings[0]["state"], "rejected");
    assert_eq!(settings[0]["stored"], 99);
    assert_eq!(settings[1]["kind"], "duration");
    assert_eq!(settings[1]["applies"], "after_restart");
    assert_eq!(settings[1]["state"], "default");
    assert_eq!(settings[2]["state"], "unavailable");
    assert_eq!(settings[2]["reason"], "Set up mail first.");
    assert_eq!(settings[2]["requires"]["id"], "mail");
}

#[test]
fn durations_are_described_in_their_largest_whole_unit() {
    assert_eq!(describe_seconds(1800), "30 minutes");
    assert_eq!(describe_seconds(3600), "1 hour");
    assert_eq!(describe_seconds(86400 * 30), "30 days");
    assert_eq!(describe_seconds(90), "90 seconds");
    assert_eq!(describe_seconds(0), "0 seconds");
}
