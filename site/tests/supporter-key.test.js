import { afterEach, expect, test } from 'bun:test';
import { generateKeyPairSync, verify } from 'node:crypto';
import { onRequestGet } from '../functions/api/supporter-key';

const { publicKey, privateKey } = generateKeyPairSync('ed25519');
const env = {
  STRIPE_SECRET_KEY: 'mock',
  STRIPE_PRICE_INDIVIDUAL: 'price_individual',
  STRIPE_PRICE_SERVER: 'price_server',
  BOPFIN_SUPPORTER_PRIVKEY: privateKey.export({ type: 'pkcs8', format: 'pem' }),
};
const item = { quantity: 1, price: { id: env.STRIPE_PRICE_INDIVIDUAL } };
const session = {
  id: 'cs_live_example123456',
  livemode: true,
  mode: 'payment',
  status: 'complete',
  payment_status: 'paid',
  amount_total: 2500,
  created: Date.UTC(2026, 11, 21) / 1000,
  line_items: { data: [item], has_more: false },
};
const originalFetch = globalThis.fetch;
afterEach(() => { globalThis.fetch = originalFetch; });

async function retrieve(data = session, config = env, id = session.id) {
  globalThis.fetch = async () => data instanceof Response ? data : Response.json(data);
  const request = new Request('https://bopfin.test/api/supporter-key?session_id=' + id);
  const res = await onRequestGet({ request, env: config });
  expect(res.headers.get('cache-control')).toContain('no-store');
  expect(res.headers.get('content-security-policy')).toContain("frame-ancestors 'none'");
  return { status: res.status, ...await res.json() };
}

test('retries return the same offline key in the server wire format', async () => {
  const result = await retrieve();
  expect(result.status).toBe(200);
  expect(result.key).toBe((await retrieve()).key);
  const [signed, signature] = result.key.split('.');
  expect(signed.startsWith('BOPFIN-SUP-')).toBe(true);
  expect(verify(null, Buffer.from(signed), publicKey, Buffer.from(signature, 'base64url'))).toBe(true);
  const payload = JSON.parse(Buffer.from(signed.slice('BOPFIN-SUP-'.length), 'base64url'));
  expect(payload).toMatchObject({ v: 1, t: 'individual', i: '2026-12-21' });
  expect(payload.id).not.toBe(session.id);
  expect(payload.n).toBeUndefined();
});

test('server tier and Unicode names fit the Rust payload and character limits', async () => {
  const result = await retrieve({
    ...session, amount_total: 9900,
    customer_details: { name: '  \n' + '🐬'.repeat(81) },
    line_items: { has_more: false, data: [{ quantity: 1, price: { id: env.STRIPE_PRICE_SERVER } }] },
  });
  expect(result.tier).toBe('server');
  const payload = Buffer.from(result.key.split('.')[0].slice('BOPFIN-SUP-'.length), 'base64url');
  expect(payload.length).toBeLessThanOrEqual(512);
  expect(JSON.parse(payload).n).toBe('🐬'.repeat(80));
});

test('only complete, paid, single-item live checkouts qualify', async () => {
  for (const overrides of [
    { id: 'different' }, { livemode: false }, { mode: 'subscription' },
    { status: 'expired' }, { status: 'open' }, { payment_status: 'unpaid' },
    { amount_total: 0 }, { created: null }, { line_items: null },
    { line_items: { has_more: true, data: [item] } },
    { line_items: { has_more: false, data: [item, item] } },
    { line_items: { has_more: false, data: [{ ...item, price: { id: 'unrelated' } }] } },
    { line_items: { has_more: false, data: [{ ...item, quantity: 2 }] } },
  ]) {
    const result = await retrieve({ ...session, ...overrides });
    expect(result.status).toBeGreaterThanOrEqual(400);
    expect(result.key).toBeUndefined();
  }
});

test('invalid links, upstream failures and missing bindings return safe JSON errors', async () => {
  expect((await retrieve(session, env, 'cs_test_example123456')).status).toBe(400);
  expect((await retrieve(session, env, session.id + '&session_id=another')).status).toBe(400);
  expect((await retrieve(session, {})).status).toBe(503);
  expect((await retrieve(new Response('Invalid JSON'))).status).toBe(502);
  expect((await retrieve(new Response('', { status: 404 }))).status).toBe(404);
  expect((await retrieve(session, { ...env, BOPFIN_SUPPORTER_PRIVKEY: 'invalid' })).status).toBe(500);
});
