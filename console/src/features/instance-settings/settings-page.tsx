import { type FormEvent, useEffect, useEffectEvent, useRef, useState } from 'react';
import { type Loaded, send, type Value } from './api';
import { SettingField } from './fields';

function valuesOf(loaded: Loaded): Record<string, Value> {
  return Object.fromEntries(loaded.groups.flatMap((g) => g.settings.map((s) => [s.key, s.value])));
}

/// Built entirely from what the server describes, so a new setting needs no change here.
export function SettingsPage({ name }: { name: string }) {
  const [data, setData] = useState<Loaded | null>(null);
  const [values, setValues] = useState<Record<string, Value>>({});
  const [error, setError] = useState('');
  const [notice, setNotice] = useState('');
  const [busy, setBusy] = useState(false);
  const controller = useRef(new AbortController());

  function accept(next: Loaded) {
    setData(next);
    setValues(valuesOf(next));
  }

  const acceptLoaded = useEffectEvent((next: Loaded) => accept(next));
  useEffect(() => {
    const c = new AbortController();
    controller.current = c;
    send(c.signal, 'GET')
      .then(acceptLoaded)
      .catch((e: unknown) => {
        if (!c.signal.aborted) setError(e instanceof Error ? e.message : 'Please try again.');
      });
    return () => c.abort();
  }, []);

  // Only what the admin changed is sent, so a default stays a default until someone picks it.
  const loaded = data ? valuesOf(data) : {};
  const changed = Object.fromEntries(
    Object.entries(values).filter(([key, value]) => loaded[key] !== value),
  );
  const changes = Object.keys(changed).length;

  async function save(e: FormEvent) {
    e.preventDefault();
    if (!data || busy || changes === 0) return;
    setBusy(true);
    setError('');
    setNotice('');
    try {
      accept(
        await send(controller.current.signal, 'PUT', { revision: data.revision, values: changed }),
      );
      setNotice(
        changes === 1 ? 'Settings saved: 1 change.' : `Settings saved: ${changes} changes.`,
      );
    } catch (failure) {
      if (!controller.current.signal.aborted)
        setError(failure instanceof Error ? failure.message : 'Please try again.');
    } finally {
      if (!controller.current.signal.aborted) setBusy(false);
    }
  }

  return (
    <main className="device-layout">
      <header className="device-heading">
        <a href="/app/manage" className="wordmark">
          {name}
        </a>
        <a href="/app/manage">Back to workspace</a>
      </header>
      <section className="device-intro">
        <div>
          <p className="eyebrow">Instance</p>
          <h1>Settings</h1>
        </div>
      </section>
      {error && (
        <p className="error" role="alert">
          {error}
        </p>
      )}
      {notice && (
        <p className="muted" role="status">
          {notice}
        </p>
      )}
      {data && (
        <form onSubmit={save}>
          {data.groups.map((group) => (
            <section className="panel" key={group.id}>
              <h2>{group.label}</h2>
              {group.settings.map((setting) => (
                <SettingField
                  key={setting.key}
                  setting={setting}
                  value={values[setting.key] ?? setting.value}
                  busy={busy}
                  onChange={(value) => setValues({ ...values, [setting.key]: value })}
                />
              ))}
            </section>
          ))}
          <div className="settings-actions">
            <button type="submit" disabled={busy || changes === 0}>
              {busy ? 'Saving…' : 'Save changes'}
            </button>
            {changes > 0 && !busy && (
              <button type="button" className="secondary" onClick={() => accept(data)}>
                Discard {changes === 1 ? '1 change' : `${changes} changes`}
              </button>
            )}
          </div>
        </form>
      )}
    </main>
  );
}
