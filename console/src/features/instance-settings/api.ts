// The instance settings API. The server describes every setting, so this file knows the shapes
// a setting can take, never which settings exist.

export type Preset = { value: number; label: string; recommended: boolean };

/// Why a setting has its value: nothing saved, saved, a saved value this release no longer
/// accepts, or unavailable because something it needs is not set up.
export type SettingState =
  | { state: 'default' }
  | { state: 'saved' }
  | { state: 'rejected'; stored: unknown; reason: string }
  | { state: 'unavailable'; reason: string };

type Common = {
  key: string;
  label: string;
  help: string;
  applies: 'now' | 'after_restart';
  requires?: { id: string; unmet: string };
} & SettingState;

export type IntegerSetting = Common & {
  kind: 'integer';
  min: number;
  max: number;
  default: number;
  unit: string;
  presets: Preset[];
  value: number;
};
export type DurationSetting = Common & {
  kind: 'duration';
  min: number;
  max: number;
  default: number;
  presets: Preset[];
  value: number;
};
export type BooleanSetting = Common & { kind: 'boolean'; default: boolean; value: boolean };
export type Setting = IntegerSetting | DurationSetting | BooleanSetting;
export type Value = number | boolean;

export type Group = { id: string; label: string; settings: Setting[] };
export type Loaded = { revision: number; groups: Group[] };

const STATES = new Set(['default', 'saved', 'rejected', 'unavailable']);

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function isSetting(value: unknown): value is Setting {
  if (!isRecord(value)) return false;
  const { key, label, help, state, kind } = value;
  if (typeof key !== 'string' || typeof label !== 'string' || typeof help !== 'string')
    return false;
  if (typeof state !== 'string' || !STATES.has(state)) return false;
  if (kind === 'boolean') return typeof value.value === 'boolean';
  if (kind === 'integer' || kind === 'duration')
    return (
      typeof value.value === 'number' &&
      typeof value.min === 'number' &&
      typeof value.max === 'number' &&
      Array.isArray(value.presets)
    );
  return false;
}

export function parseLoaded(value: unknown): Loaded {
  const fail = () => {
    throw new Error('The server returned settings this console cannot read. Reload the page.');
  };
  if (!isRecord(value) || typeof value.revision !== 'number' || !Array.isArray(value.groups))
    return fail();
  for (const group of value.groups) {
    if (!isRecord(group) || typeof group.id !== 'string' || !Array.isArray(group.settings))
      return fail();
    if (!group.settings.every(isSetting)) return fail();
  }
  return value as Loaded;
}

function refusal(status: number, message?: unknown) {
  if (status === 401) return 'Sign in to change settings.';
  if (status === 403) return 'Only an instance admin can change settings.';
  if (status === 409) return 'Someone else changed these settings. Reload to see the latest.';
  return typeof message === 'string' ? message : 'Please try again.';
}

export async function send(
  signal: AbortSignal,
  method: 'GET' | 'PUT',
  body?: { revision: number; values: Record<string, Value> },
): Promise<Loaded> {
  const response = await fetch('/v1/instance/settings', {
    method,
    credentials: 'same-origin',
    signal,
    headers: { 'Content-Type': 'application/json', 'X-Rroflow-Request': 'dashboard' },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const data: unknown = await response.json().catch(() => null);
  if (!response.ok)
    throw new Error(refusal(response.status, isRecord(data) ? data.error : undefined));
  return parseLoaded(data);
}

/// A length of time in its largest whole unit, as the server words it.
export function describeSeconds(seconds: number) {
  const units: [number, string][] = [
    [86400, 'day'],
    [3600, 'hour'],
    [60, 'minute'],
    [1, 'second'],
  ];
  const [size, name] = units.find(([size]) => seconds !== 0 && seconds % size === 0) ?? [
    1,
    'second',
  ];
  const count = seconds / size;
  return `${count} ${name}${count === 1 ? '' : 's'}`;
}
