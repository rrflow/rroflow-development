import type { ReactNode } from 'react';
import { describeSeconds, type Preset, type Setting, type Value } from './api';

type FieldProps<S extends Setting> = {
  setting: S;
  value: S['value'];
  busy: boolean;
  onChange: (value: S['value']) => void;
};

function Presets({
  presets,
  value,
  busy,
  onChange,
}: {
  presets: Preset[];
  value: number;
  busy: boolean;
  onChange: (value: number) => void;
}) {
  if (presets.length === 0) return null;
  return (
    <div className="settings-presets">
      {presets.map((preset) => (
        <button
          type="button"
          key={preset.value}
          className={value === preset.value ? undefined : 'secondary'}
          aria-pressed={value === preset.value}
          disabled={busy}
          onClick={() => onChange(preset.value)}
        >
          {preset.label}
          {preset.recommended ? ' (recommended)' : ''}
        </button>
      ))}
    </div>
  );
}

function IntegerField({
  setting,
  value,
  busy,
  onChange,
}: FieldProps<Setting & { kind: 'integer' }>) {
  return (
    <>
      <Presets presets={setting.presets} value={value} busy={busy} onChange={onChange} />
      <div className="settings-amount">
        <input
          id={setting.key}
          type="number"
          min={setting.min}
          max={setting.max}
          step={1}
          value={value}
          disabled={busy}
          required
          onChange={(e) => onChange(Number(e.target.value))}
        />
        {setting.unit && <span className="muted">{setting.unit}</span>}
      </div>
    </>
  );
}

const UNITS: [number, string][] = [
  [86400, 'days'],
  [3600, 'hours'],
  [60, 'minutes'],
];

function unitFor(seconds: number) {
  return UNITS.find(([size]) => seconds % size === 0)?.[0] ?? 60;
}

function DurationField({
  setting,
  value,
  busy,
  onChange,
}: FieldProps<Setting & { kind: 'duration' }>) {
  const unit = unitFor(value);
  return (
    <>
      <Presets presets={setting.presets} value={value} busy={busy} onChange={onChange} />
      <div className="settings-amount">
        <input
          id={setting.key}
          type="number"
          min={1}
          step={1}
          value={Math.round(value / unit)}
          disabled={busy}
          required
          onChange={(e) => onChange(Number(e.target.value) * unit)}
        />
        <select
          aria-label={`${setting.label} unit`}
          value={unit}
          disabled={busy}
          onChange={(e) => onChange(Math.round(value / unit) * Number(e.target.value))}
        >
          {UNITS.map(([size, name]) => (
            <option key={size} value={size}>
              {name}
            </option>
          ))}
        </select>
      </div>
      <p className="muted">
        Between {describeSeconds(setting.min)} and {describeSeconds(setting.max)}.
      </p>
    </>
  );
}

function BooleanField({
  setting,
  value,
  busy,
  onChange,
}: FieldProps<Setting & { kind: 'boolean' }>) {
  const unavailable = setting.state === 'unavailable';
  return (
    <label className="settings-switch">
      <input
        id={setting.key}
        type="checkbox"
        checked={value}
        disabled={busy || unavailable}
        onChange={(e) => onChange(e.target.checked)}
      />
      {value ? 'On' : 'Off'}
    </label>
  );
}

/// What the console says about where a value came from, when it is worth saying.
function StateNote({ setting }: { setting: Setting }) {
  switch (setting.state) {
    case 'rejected':
      return (
        <p className="settings-note warning" role="note">
          The saved value {JSON.stringify(setting.stored)} is no longer accepted: {setting.reason}{' '}
          The default is in use until you save a new value.
        </p>
      );
    case 'unavailable':
      return (
        <p className="settings-note" role="note">
          {setting.reason}
        </p>
      );
    case 'default':
      return <p className="muted">Using the default.</p>;
    default:
      return null;
  }
}

export function SettingField({
  setting,
  value,
  busy,
  onChange,
}: {
  setting: Setting;
  value: Value;
  busy: boolean;
  onChange: (value: Value) => void;
}) {
  let input: ReactNode;
  if (setting.kind === 'boolean')
    input = (
      <BooleanField setting={setting} value={value === true} busy={busy} onChange={onChange} />
    );
  else if (setting.kind === 'duration')
    input = (
      <DurationField setting={setting} value={Number(value)} busy={busy} onChange={onChange} />
    );
  else
    input = (
      <IntegerField setting={setting} value={Number(value)} busy={busy} onChange={onChange} />
    );
  return (
    <div className="settings-field">
      <label htmlFor={setting.key}>
        {setting.label}
        {setting.applies === 'after_restart' && (
          <span className="badge" title="Saved changes take effect after the service restarts">
            Takes effect after a restart
          </span>
        )}
      </label>
      <p className="muted">{setting.help}</p>
      {input}
      <StateNote setting={setting} />
    </div>
  );
}
