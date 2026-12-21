import { breeze, options, syncAllSwitches } from '../components';
import { icons } from '../icons';
import { esc, qs } from '../lib/dom';

export const STRIPE_INDIVIDUAL_URL = 'https://buy.stripe.com/9B628tfdK2Hh8GSaFOcjS00';
export const STRIPE_SERVER_URL = 'https://buy.stripe.com/fZubJ39Tq2HhaP07tCcjS01';

const tiers = [
  {
    name: 'Individual', price: 25, url: STRIPE_INDIVIDUAL_URL, scene: 'ridge',
    description: 'For you and your household.',
  },
  {
    name: 'Server', price: 99, url: STRIPE_SERVER_URL, scene: 'tides',
    description: 'For family and friends on one server.',
  },
];

// Match the active Supporter card in the web app's Settings → Support section.
function badge(tier: string, name?: string | null, issued?: string): string {
  const day = issued && new Date(issued + 'T00:00:00').toLocaleDateString('en-US', {
    month: 'short', day: 'numeric', year: 'numeric',
  });
  return `<div class="supporter-badge">
    <span class="badge-spark">${icons.sparkles}</span>
    <div><strong>Bopfin Supporter</strong>
      <div class="badge-details"><span class="badge-tier">${tier} Supporter</span>
        ${name ? `<bdi>${esc(name)}</bdi>` : ''}
        ${day ? `<span>since ${esc(day)}</span>` : ''}
      </div>
    </div>
  </div>`;
}

export function previewTier(button: HTMLElement): void {
  const preview = button.closest<HTMLElement>('.badge-preview')!;
  preview.querySelectorAll('button').forEach(b => b.setAttribute('aria-pressed', String(b === button)));
  qs('.badge-tier', preview)!.textContent = tiers[Number(button.dataset.index)].name + ' Supporter';
  syncAllSwitches(preview, true);
}

export function support(): string {
  return `<section class="content subpage support-page">
    ${breeze()}
    <h1>Support <em>Bopfin${icons.heart}</em></h1>
    <p class="support-lead">Bopfin is free and open source. If you enjoy using it, a one-time contribution helps fund the next release.</p>
    <div class="trust-strip">
      <span>${icons.check} No subscription</span>
      <span>${icons.check} No locked features</span>
      <span>${icons.check} 100% offline key</span>
    </div>
    <div class="tiers">
      ${tiers.map(tier => `<article class="card tier-card ${tier.scene}">
        <img class="tier-landscape" src="/${tier.scene}.svg" alt="" width="1200" height="340">
        <div class="tier-body">
          <div class="tier-head">
            <h2>${tier.name} Supporter</h2>
            <div class="tier-price"><strong>$${tier.price}</strong><span>one-time</span></div>
          </div>
          <p>${tier.description}</p>
          <a class="btn primary" href="${tier.url}" rel="noreferrer">Get ${tier.name} Key ${icons.arrowRight}</a>
        </div>
      </article>`).join('')}
    </div>
    <div class="checkout-note">${icons.lock} Checkout with Stripe · Prices in USD</div>
    <div class="badge-tour">
      <div>
        <h2>A thank-you in Settings</h2>
        <p>Both tiers add a badge to your server. Everyone can see the tier. Only admins see the name and date.</p>
        <p>After checkout, sign in as an admin and paste your key into <strong>Settings → Support</strong>. Your server verifies the Ed25519 signature offline.</p>
      </div>
      <div class="badge-preview card">
        <div class="preview-head"><span>Badge preview</span>
          ${options('Preview supporter badge', 'preview-tier', tiers.map(tier => tier.name), 0)}
        </div>
        <div aria-live="polite">${badge('Individual', 'Sam', '2026-12-21')}</div>
      </div>
    </div>
  </section>`;
}

export function supportThanks(): string {
  return `<section class="content subpage support-page thanks-page">
    ${breeze()}
    <h1>Your Supporter <em>Key</em></h1>
    <div class="card thanks-box" id="supporter-result" aria-live="polite"></div>
    <a class="thanks-back" href="/support">← Back to Support</a>
  </section>`;
}

interface KeyResponse {
  key?: string;
  tier?: 'individual' | 'server';
  name?: string | null;
  issued_at?: string;
  error?: string;
}

function notice(title: string, message: string, retry = false): string {
  return `<div class="thanks-notice">
    <span class="badge-spark">${icons.key}</span>
    <h2>${title}</h2>
    <p>${esc(message)}</p>
    ${retry ? '<button type="button" class="btn primary" data-action="retry-supporter-key">Try again</button>' : ''}
  </div>`;
}

export async function initSupportThanks(): Promise<void> {
  const box = qs<HTMLElement>('#supporter-result');
  if (!box) return;
  const ids = new URLSearchParams(location.search).getAll('session_id');
  const sessionId = ids[0];
  if (ids.length !== 1 || !sessionId) {
    box.innerHTML = notice('Looking for your key?', 'This link has no checkout details. If you’ve paid, open the original return link from your browser history. There’s no need to pay again.');
    return;
  }

  box.innerHTML = '<div class="thanks-loading">Checking your payment with Stripe…</div>';
  try {
    const res = await fetch(`/api/supporter-key?session_id=${encodeURIComponent(sessionId)}`, {
      cache: 'no-store', referrerPolicy: 'no-referrer', signal: AbortSignal.timeout(20000),
    });
    const data = (await res.json()) as KeyResponse;
    if (!res.ok || !data.key?.startsWith('BOPFIN-SUP-') || !['server', 'individual'].includes(data.tier ?? '')) {
      const retry = res.status === 402 || res.status === 429 || res.status >= 500 || res.ok;
      const title = retry ? 'Your key isn’t ready yet' : 'Check your checkout link';
      box.innerHTML = notice(title, data.error || 'We couldn’t confirm your checkout. Please try again in a moment.', retry);
      return;
    }
    const tier = data.tier === 'server' ? 'Server' : 'Individual';
    box.innerHTML = `<div class="thanks-ready">
      ${badge(tier, data.name, data.issued_at)}
      <h2>Thank you for supporting Bopfin!</h2>
      <p>Save a copy of your key and keep this link private. Your key works offline and never expires.</p>
      <div class="key-row">
        <code class="supporter-key" tabindex="0">${esc(data.key)}</code>
        <button type="button" class="btn primary" data-action="copy" aria-label="Copy key">${icons.copy} <span role="status" data-label="Copy key">Copy key</span></button>
      </div>
      <ol class="thanks-steps">
        <li>Sign in to your Bopfin server as an administrator.</li>
        <li>Open <strong>Settings → Support</strong> and paste the full key.</li>
        <li>Select <strong>Activate key</strong> to see your badge.</li>
      </ol>
    </div>`;
  } catch {
    box.innerHTML = notice('We couldn’t retrieve your key', 'Check your connection and try again. If you’ve already paid, keep this link private and use it to return later.', true);
  }
}
