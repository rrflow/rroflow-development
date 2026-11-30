import { lazy, Suspense } from 'react';

// Only instance admins open settings, so the screen loads on demand and stays out of the
// bundle every member downloads.
const SettingsPage = lazy(() =>
  import('./settings-page').then((module) => ({ default: module.SettingsPage })),
);

export function SettingsScreen({ name }: { name: string }) {
  return (
    <Suspense
      fallback={
        <p className="muted" role="status">
          Loading settings…
        </p>
      }
    >
      <SettingsPage name={name} />
    </Suspense>
  );
}
