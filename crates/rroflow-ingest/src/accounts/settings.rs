//! Sign-in settings, changed by an instance admin in the panel.
//!
//! Each request reads one [`SignIn`] and uses it throughout, so a change saved mid-request never
//! mixes two revisions.
use super::{AccountConfig, Accounts, MAX_PASSWORD_CHARS, PasswordPolicy};
use rroflow_registry::{Applies, Definition, Group, Kind, Requirement, Snapshot, preset};

pub(crate) const PASSWORD_MIN_LENGTH: &str = "password_min_length";
pub(crate) const SIGNUP_ENABLED: &str = "signup_enabled";
pub(crate) const SESSION_LIFETIME: &str = "session_lifetime";
pub(crate) const SESSIONS_PER_PERSON: &str = "sessions_per_person";
pub(crate) const EMAIL_LINK_LIFETIME: &str = "email_link_lifetime";
pub(crate) const INSTANCE_ATTEMPTS: &str = "instance_attempts";
pub(crate) const ADDRESS_ATTEMPTS: &str = "address_attempts";

/// Met when the file configures an SMTP server. Moves with email settings into the panel next.
pub(crate) const EMAIL_DELIVERY: &str = "email_delivery";

/// `[accounts]` file keys that are now panel settings, with the setting each became.
pub(crate) const MOVED_TO_PANEL: &[(&str, &str)] = &[
    ("signup_enabled", SIGNUP_ENABLED),
    ("session_ttl_seconds", SESSION_LIFETIME),
    ("sessions_per_user", SESSIONS_PER_PERSON),
    ("action_ttl_seconds", EMAIL_LINK_LIFETIME),
    ("global_attempts", INSTANCE_ATTEMPTS),
    ("email_attempts", ADDRESS_ATTEMPTS),
];

const HOUR: i64 = 3600;
const DAY: i64 = 86400;

pub(crate) const SIGN_IN: Group = Group {
    id: "sign_in",
    label: "Sign-in and passwords",
    settings: &[
        Definition {
            key: PASSWORD_MIN_LENGTH,
            label: "Minimum password length",
            help: "Applies when someone sets a new password. Existing passwords keep working.",
            kind: Kind::Integer {
                min: 8,
                max: 18,
                default: 8,
                unit: "characters",
                presets: &[
                    preset(8, "8", false),
                    preset(10, "10", false),
                    preset(12, "12", false),
                    preset(15, "15", true),
                    preset(18, "18", true),
                ],
            },
            applies: Applies::Now,
            requires: None,
        },
        Definition {
            key: SIGNUP_ENABLED,
            label: "Anyone can create an account",
            help: "Lets anyone who can reach this instance register with an email address. Off, only the admin and people already registered can sign in.",
            kind: Kind::Boolean { default: false },
            applies: Applies::Now,
            requires: Some(Requirement {
                id: EMAIL_DELIVERY,
                unmet: "Needs email delivery, so new accounts can confirm their address. Set up SMTP first.",
            }),
        },
        Definition {
            key: SESSION_LIFETIME,
            label: "Stay signed in for",
            help: "How long a sign-in lasts before the person signs in again. Applies to new sign-ins.",
            kind: Kind::Duration {
                min: 300,
                max: 30 * DAY,
                default: DAY,
                presets: &[
                    preset(HOUR, "1 hour", false),
                    preset(8 * HOUR, "8 hours", false),
                    preset(DAY, "1 day", true),
                    preset(7 * DAY, "7 days", false),
                    preset(30 * DAY, "30 days", false),
                ],
            },
            applies: Applies::Now,
            requires: None,
        },
        Definition {
            key: SESSIONS_PER_PERSON,
            label: "Signed-in devices per person",
            help: "Signing in on one more device ends that person's oldest sign-in.",
            kind: Kind::Integer {
                min: 1,
                max: 100,
                default: 10,
                unit: "devices",
                presets: &[
                    preset(1, "1", false),
                    preset(3, "3", false),
                    preset(10, "10", true),
                    preset(25, "25", false),
                ],
            },
            applies: Applies::Now,
            requires: None,
        },
        Definition {
            key: EMAIL_LINK_LIFETIME,
            label: "Email links work for",
            help: "How long a registration or password-reset link works after it is sent.",
            kind: Kind::Duration {
                min: 300,
                max: DAY,
                default: 1800,
                presets: &[
                    preset(900, "15 minutes", false),
                    preset(1800, "30 minutes", true),
                    preset(HOUR, "1 hour", false),
                    preset(DAY, "1 day", false),
                ],
            },
            applies: Applies::Now,
            requires: None,
        },
        Definition {
            key: INSTANCE_ATTEMPTS,
            label: "Attempts across the instance",
            help: "Sign-in, email and link attempts allowed from everyone combined in any 10 minutes, for each kind of attempt.",
            kind: Kind::Integer {
                min: 1,
                max: 100_000,
                default: 300,
                unit: "attempts",
                presets: &[
                    preset(100, "100", false),
                    preset(300, "300", true),
                    preset(1000, "1,000", false),
                ],
            },
            applies: Applies::Now,
            requires: None,
        },
        Definition {
            key: ADDRESS_ATTEMPTS,
            label: "Attempts per email address",
            help: "Sign-in and email attempts allowed for one address in any 10 minutes, for each kind of attempt.",
            kind: Kind::Integer {
                min: 1,
                max: 100,
                default: 5,
                unit: "attempts",
                presets: &[
                    preset(3, "3", false),
                    preset(5, "5", true),
                    preset(10, "10", false),
                ],
            },
            applies: Applies::Now,
            requires: None,
        },
    ],
};

/// Whether a sign-in requirement is met by what the file configures.
pub(crate) fn met(accounts: Option<&AccountConfig>, requirement: &str) -> bool {
    match requirement {
        EMAIL_DELIVERY => accounts.is_some_and(|a| a.smtp.is_some()),
        _ => false,
    }
}

/// The sign-in settings one request runs with.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SignIn {
    pub(crate) signup: bool,
    pub(crate) session_seconds: i64,
    pub(crate) sessions_per_person: i64,
    pub(crate) link_seconds: i64,
    pub(crate) instance_attempts: i32,
    pub(crate) address_attempts: i32,
    pub(crate) password: PasswordPolicy,
}

impl SignIn {
    pub(crate) fn from_snapshot(snapshot: &Snapshot) -> anyhow::Result<Self> {
        let registry = crate::settings::REGISTRY;
        let (low, high) = registry
            .recommended_range(PASSWORD_MIN_LENGTH)
            .unwrap_or((0, 0));
        let attempts = |key| -> anyhow::Result<i32> { Ok(i32::try_from(snapshot.integer(key)?)?) };
        Ok(Self {
            signup: snapshot.boolean(SIGNUP_ENABLED)?,
            session_seconds: snapshot.seconds(SESSION_LIFETIME)?,
            sessions_per_person: snapshot.integer(SESSIONS_PER_PERSON)?,
            link_seconds: snapshot.seconds(EMAIL_LINK_LIFETIME)?,
            instance_attempts: attempts(INSTANCE_ATTEMPTS)?,
            address_attempts: attempts(ADDRESS_ATTEMPTS)?,
            password: PasswordPolicy {
                min: usize::try_from(snapshot.integer(PASSWORD_MIN_LENGTH)?)?,
                max: MAX_PASSWORD_CHARS,
                recommended_min: usize::try_from(low)?,
                recommended_max: usize::try_from(high)?,
            },
        })
    }
}

impl Accounts {
    /// Reads the current sign-in settings once, for one request.
    pub(crate) async fn sign_in(&self) -> anyhow::Result<SignIn> {
        let snapshot = crate::settings::snapshot(&self.pool, |id| met(Some(&self.cfg), id)).await?;
        SignIn::from_snapshot(&snapshot)
    }
}

#[cfg(test)]
impl SignIn {
    /// The defaults with open signup on, as the account test fixture runs.
    pub(crate) fn fixture() -> Self {
        let document = serde_json::json!({SIGNUP_ENABLED: true});
        let document = document.as_object().expect("an object");
        Self::from_snapshot(&crate::settings::REGISTRY.resolve(document, 0, |_| true))
            .expect("the registry declares every sign-in setting")
    }
}
