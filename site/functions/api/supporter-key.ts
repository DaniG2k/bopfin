interface Env {
  STRIPE_SECRET_KEY?: string;
  BOPFIN_SUPPORTER_PRIVKEY?: string;
  STRIPE_PRICE_INDIVIDUAL?: string;
  STRIPE_PRICE_SERVER?: string;
}

interface StripeSession {
  id: string;
  livemode: boolean;
  mode: string;
  amount_total: number;
  status?: string;
  payment_status?: string;
  created: number;
  customer_details?: {
    name?: string | null;
  } | null;
  line_items?: {
    has_more: boolean;
    data?: Array<{
      quantity: number;
      price?: { id?: string | null } | null;
    }>;
  };
}

const SESSION_ID_RE = /^cs_live_[A-Za-z0-9]{10,120}$/;

function json(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: {
      'Content-Type': 'application/json; charset=utf-8',
      'Cache-Control': 'private, no-store',
      'Content-Security-Policy': "default-src 'none'; base-uri 'none'; frame-ancestors 'none'",
      'Cross-Origin-Resource-Policy': 'same-origin',
      'Referrer-Policy': 'no-referrer',
      'X-Robots-Tag': 'noindex, nofollow',
      'X-Frame-Options': 'DENY',
      'X-Content-Type-Options': 'nosniff',
    },
  });
}

function toBase64Url(bytes: Uint8Array): string {
  let binary = '';
  for (let i = 0; i < bytes.length; i++) binary += String.fromCharCode(bytes[i]);
  return btoa(binary).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

// Accept PKCS#8 PEM/base64 and the 32-byte hex seed used by bopfin-keygen.
function privateKeyBytes(b64: string): Uint8Array<ArrayBuffer> {
  if (/^[0-9a-f]{64}$/i.test(b64)) {
    const der = '302e020100300506032b657004220420' + b64;
    return Uint8Array.from(der.match(/../g)!, octet => parseInt(octet, 16));
  }
  const clean = b64.replace(/-----BEGIN [^-]+-----|-----END [^-]+-----|\s+/g, '');
  const binary = atob(clean);
  const out = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i++) out[i] = binary.charCodeAt(i);
  return out;
}

function cleanName(raw: string | null | undefined): string | undefined {
  if (typeof raw !== 'string') return undefined;
  // Match Rust's Unicode character limit without splitting a surrogate pair.
  const chars = Array.from(raw.replace(/[\p{Cc}\p{Cs}]/gu, '').trim());
  return chars.slice(0, 80).join('').trimEnd() || undefined;
}

export async function onRequestGet(context: { request: Request; env: Env }): Promise<Response> {
  const { request, env } = context;
  const ids = new URL(request.url).searchParams.getAll('session_id');
  const sessionId = ids[0];
  if (ids.length !== 1 || !SESSION_ID_RE.test(sessionId)) {
    return json({ error: 'Open the original link from your Stripe checkout to retrieve your key.' }, 400);
  }

  const { STRIPE_SECRET_KEY, STRIPE_PRICE_INDIVIDUAL, STRIPE_PRICE_SERVER, BOPFIN_SUPPORTER_PRIVKEY } = env;
  if (!STRIPE_SECRET_KEY || !BOPFIN_SUPPORTER_PRIVKEY || !STRIPE_PRICE_INDIVIDUAL ||
      !STRIPE_PRICE_SERVER || STRIPE_PRICE_INDIVIDUAL === STRIPE_PRICE_SERVER) {
    return json({ error: 'Key delivery is temporarily unavailable. Keep this link and try again later.' }, 503);
  }

  let session: StripeSession;
  try {
    const res = await fetch(
      `https://api.stripe.com/v1/checkout/sessions/${sessionId}?expand[]=line_items`,
      {
        headers: { Authorization: `Bearer ${STRIPE_SECRET_KEY}` },
        redirect: 'error',
        signal: AbortSignal.timeout(12000),
      },
    );
    if (res.status === 404) {
      return json({ error: 'Checkout not found. Reopen the original page Stripe sent you to after payment.' }, 404);
    }
    if (!res.ok) throw new Error('Stripe unavailable');
    session = await res.json() as StripeSession;
    if (session?.id !== sessionId || !Number.isSafeInteger(session.created) ||
        session.created <= 0 || session.created > 253402300799) {
      throw new Error('Invalid Stripe response');
    }
  } catch {
    return json({ error: 'We couldn’t confirm your checkout with Stripe. Try again in a moment.' }, 502);
  }

  // Never sign test purchases with the production key. Only the two configured
  // one-time prices are eligible, with one item and no further pages of items.
  if (session.livemode !== true || session.mode !== 'payment') {
    return json({ error: 'This checkout is not for a Bopfin Supporter Key.' }, 400);
  }
  if (session.status === 'expired') {
    return json({ error: 'This checkout expired before payment was completed.' }, 410);
  }
  if (session.status !== 'complete' || session.payment_status !== 'paid') {
    return json({ error: 'Stripe hasn’t confirmed payment yet. Keep this page open and try again later.' }, 402);
  }
  const items = session.line_items?.data;
  if (!Number.isSafeInteger(session.amount_total) || session.amount_total <= 0 ||
      session.line_items?.has_more !== false || !Array.isArray(items) ||
      items.length !== 1 || items[0]?.quantity !== 1) {
    return json({ error: 'We couldn’t match this payment to a single Supporter Key.' }, 400);
  }
  const priceId = items[0].price?.id;
  if (priceId !== STRIPE_PRICE_SERVER && priceId !== STRIPE_PRICE_INDIVIDUAL) {
    return json({ error: 'This payment is not for a Bopfin Supporter Key.' }, 400);
  }

  const tier = priceId === STRIPE_PRICE_SERVER ? 'server' : 'individual';
  const name = cleanName(session.customer_details?.name);
  const issuedAt = new Date(session.created * 1000).toISOString().slice(0, 10);
  const encoder = new TextEncoder();
  try {
    // The key is readable. Keep it deterministic for retries without including
    // the checkout URL's session ID in the signed receipt.
    const receipt = await crypto.subtle.digest('SHA-256', encoder.encode(sessionId));
    const payload = { v: 1, t: tier, n: name, i: issuedAt, id: toBase64Url(new Uint8Array(receipt)) };
    const bytes = encoder.encode(JSON.stringify(payload));
    if (bytes.byteLength > 512) throw new Error('Supporter payload exceeds server limit');
    const signed = `BOPFIN-SUP-${toBase64Url(bytes)}`;
    const pkcs8 = privateKeyBytes(BOPFIN_SUPPORTER_PRIVKEY.trim());
    const signingKey = await crypto.subtle.importKey('pkcs8', pkcs8, 'Ed25519', false, ['sign']);
    const signature = await crypto.subtle.sign('Ed25519', signingKey, encoder.encode(signed));
    return json({
      key: `${signed}.${toBase64Url(new Uint8Array(signature))}`,
      tier,
      name: name ?? null,
      issued_at: issuedAt,
    });
  } catch {
    return json({ error: 'We couldn’t issue your key. Keep this link and try again later.' }, 500);
  }
}
