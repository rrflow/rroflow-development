// Isolated native account service. Inspecting its encrypted outbox substitutes for
// mailbox delivery ONLY; the production API has no token-reading test endpoint.

import { execFile, spawn } from 'node:child_process';
import { createDecipheriv, createHash, generateKeyPairSync, randomBytes } from 'node:crypto';
import { mkdtemp, writeFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { promisify } from 'node:util';
import pg from 'pg';

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
export async function nativeFixture(
  database,
  {
    device = false,
    resourceLoopback = false,
    native = true,
    federation = false,
    providerLabel = 'Nomen',
    local = false,
    attempt = 1,
  } = {},
) {
  const schema = 'native_ui_' + randomBytes(12).toString('hex');
  const admin = new pg.Client({ connectionString: database });
  await admin.connect();
  await admin.query(`CREATE SCHEMA ${schema}`);
  const url = new URL(database);
  url.searchParams.set('options', `-csearch_path=${schema}`);
  const sql = new pg.Client({ connectionString: url.toString() });
  await sql.connect();
  const root = await mkdtemp(join(tmpdir(), 'rroflow-native-ui-'));
  const key = randomBytes(32),
    keyFile = join(root, 'keys.json'),
    config = join(root, 'service.toml');
  await writeFile(
    keyFile,
    JSON.stringify({ active: 'fixture', keys: { fixture: key.toString('hex') } }),
    { mode: 0o600 },
  );
  const finder = createServer();
  await new Promise((r) => finder.listen(0, '127.0.0.1', r));
  const port = finder.address().port;
  await new Promise((r) => finder.close(r));
  const base = `http://127.0.0.1:${port}`,
    origin = local ? `http://localhost:${port}` : 'https://native-account.example.test';
  const tomlPath = (p) => JSON.stringify(p.replaceAll('\\', '/'));
  const nativeConfig = native
    ? `[accounts]
origin = "${origin}"
encryption_keys_file = ${tomlPath(keyFile)}
[accounts.smtp]
host = "smtp.example.test"
port = 587
from = "accounts@example.test"
credentials_file = ${tomlPath(join(root, 'not-used.json'))}
${
  device
    ? `[accounts.device]
resource = "${resourceLoopback ? base : origin}"
[[accounts.device.clients]]
id = "fixture-collector"
name = "Fixture collector"
`
    : ''
}`
    : '';
  let federationConfig = '';
  const issuer = 'https://signin-nomen.example.test';
  if (federation) {
    const identityFile = join(root, 'identity.json');
    const { privateKey } = generateKeyPairSync('rsa', {
      modulusLength: 2048,
      privateKeyEncoding: { type: 'pkcs8', format: 'pem' },
      publicKeyEncoding: { type: 'spki', format: 'pem' },
    });
    await writeFile(
      identityFile,
      JSON.stringify({
        type: 'application',
        keyId: 'signin-fixture',
        clientId: 'signin-ingest',
        key: privateKey,
      }),
      { mode: 0o600 },
    );
    federationConfig = `[nomen]
issuer = "${issuer}"
audiences = ["signin-project"]
clients = ["signin-browser"]
key_file = ${tomlPath(identityFile)}
[browser]
origin = "${origin}"
client_id = "signin-browser"
session_keys_file = ${tomlPath(keyFile)}
`;
  }
  await writeFile(
    config,
    `listen = "127.0.0.1:${port}"
${nativeConfig}
${federationConfig}
${
  !native && !federation
    ? `[[devspace]]
id = "signin_unavailable_fixture"
key_sha256 = ["${createHash('sha256').update(randomBytes(32)).digest('hex')}"]
`
    : ''
}
[brand]
federation_label = ${JSON.stringify(providerLabel)}
`,
  );
  const env = { ...process.env, RROFLOW_DATABASE_URL: url.toString() };
  delete env.RROFLOW_INGEST_CONFIG;
  const child = spawn(resolve(process.env.RROFLOW_UI_BINARY), ['serve', '--config', config], {
    env,
    windowsHide: true,
    stdio: ['ignore', 'ignore', 'pipe'],
  });
  let stderr = '';
  child.stderr.on('data', (chunk) => {
    stderr = (stderr + chunk).slice(-4000);
  });
  // A fixture server that stops on its own mid-test would otherwise surface only as a refused
  // connection. Print what it said so the cause is visible in the CI log.
  let closing = false;
  const exited = new Promise((r) =>
    child.once('exit', (code, signal) => {
      if (!closing)
        console.error(
          `Fixture server on port ${port} exited unexpectedly (${signal || code}): ${stderr}`,
        );
      r();
    }),
  );
  const close = async () => {
    closing = true;
    child.kill();
    await Promise.race([exited, sleep(5000)]);
    await sql.end();
    await admin.query(`DROP SCHEMA ${schema} CASCADE`);
    await admin.end();
  };
  try {
    // The port was free when chosen, but another process can take it before this server binds.
    // Ready means this child printed that it is listening on the port and still runs, not just that
    // something answered /readyz there.
    const listening = `listening on 127.0.0.1:${port} `;
    let ready = false;
    for (let i = 0; i < 200; i++) {
      if (child.exitCode !== null || child.signalCode !== null) break;
      if (stderr.includes(listening)) {
        try {
          if ((await fetch(base + '/readyz')).ok) {
            ready = true;
            break;
          }
        } catch {}
      }
      await sleep(50);
    }
    if (ready && (child.exitCode !== null || child.signalCode !== null)) ready = false;
    if (!ready) {
      const error = new Error('Native fixture did not become ready: ' + stderr);
      error.bindFailed = /bind 127\.0\.0\.1:\d+/.test(stderr);
      throw error;
    }
    // Open signup is a panel setting, saved here as an admin would save it.
    if (native)
      await sql.query(
        `INSERT INTO instance_settings(singleton,document,revision) VALUES(true,'{"signup_enabled":true}',1)`,
      );
    return {
      origin,
      base,
      close,
      sql,
      issuer,
      async setupPassword(...args) {
        const { stdout } = await promisify(execFile)(
          resolve(process.env.RROFLOW_UI_BINARY),
          ['first-run', '--config', config, ...args],
          { env, windowsHide: true },
        );
        return stdout.match(/rrsetup-[0-9A-Z-]+/)[0];
      },
      async connect(page) {
        if (local) return;
        // Browser stays on HTTPS and enforces Secure cookies. Requests are carried
        // to the real loopback Rust service as a TLS-terminating proxy would do.
        await page.route('**/*', async (route) => {
          const u = new URL(route.request().url());
          if (u.origin !== origin) return route.abort();
          // A page can still be loading in the background when its test ends. Once the fixture is
          // closing, those late requests are dropped instead of failing the finished test.
          let response;
          try {
            response = await route.fetch({ url: base + u.pathname + u.search, maxRedirects: 0 });
          } catch (e) {
            if (closing) return route.abort().catch(() => {});
            throw e;
          }
          await route.fulfill({ response }).catch((e) => {
            if (!closing) throw e;
          });
        });
      },
      async mailLink(email) {
        const { rows } = await sql.query(
          'SELECT a.*,o.key_id,o.nonce,o.ciphertext FROM native_actions a JOIN native_mail_outbox o USING(token_sha256) WHERE a.email=$1 ORDER BY a.created_at DESC LIMIT 1',
          [email],
        );
        if (rows.length !== 1) throw new Error('Expected exactly one queued mailbox action');
        const r = rows[0],
          aad = JSON.stringify([
            'rroflow.native-mail/v1',
            r.context_sha256,
            r.token_sha256,
            r.email,
            r.purpose,
            Math.floor(r.expires_at.getTime() / 1000),
            r.key_id,
          ]);
        const decipher = createDecipheriv('aes-256-gcm', key, r.nonce);
        decipher.setAAD(Buffer.from(aad));
        decipher.setAuthTag(r.ciphertext.subarray(-16));
        const token = Buffer.concat([
          decipher.update(r.ciphertext.subarray(0, -16)),
          decipher.final(),
        ]).toString();
        if (createHash('sha256').update(token).digest('hex') !== r.token_sha256)
          throw new Error('Action digest mismatch');
        return origin + '/app/account#' + token;
      },
    };
  } catch (e) {
    await close();
    if (e.bindFailed && attempt < 3)
      return nativeFixture(database, {
        device,
        resourceLoopback,
        native,
        federation,
        providerLabel,
        local,
        attempt: attempt + 1,
      });
    throw e;
  }
}
