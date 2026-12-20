import { commandLine, options, update } from '../components';
import { icons } from '../icons';

const tsInstall = 'curl -fsSL https://tailscale.com/install.sh | sh && sudo tailscale up';
const bopfinLocal = 'bopfin serve --host 127.0.0.1 --port 8096';
const serveService = 'tailscale serve --bg --service=svc:bopfin --https=443 http://127.0.0.1:8096';
const serveNode = 'tailscale serve --bg http://127.0.0.1:8096';
const composeLocal = `services:
  bopfin:
    image: ghcr.io/danig2k/bopfin:latest
    ports: ["127.0.0.1:8096:8096"]
    devices: ["/dev/dri:/dev/dri"]
    volumes:
      - bopfin_data:/data
      - /media:/media:ro
volumes:
  bopfin_data: {}`;

let mode = 0;

function body(): string {
  if (mode === 1) {
    return `<h2>Instant Machine URL</h2>
      <p>Fastest path — zero admin console setup. Expose Bopfin privately at <code>https://&lt;your-machine&gt;.&lt;tailnet&gt;.ts.net</code>.</p>
      ${commandLine(tsInstall)}
      ${commandLine(bopfinLocal)}
      ${commandLine(serveNode)}
      <p>Tailscale automatically provisions a trusted TLS certificate and proxies HTTPS traffic straight to localhost without opening firewall ports.</p>`;
  }
  return `<h2>Dedicated Tailscale Service (Recommended)</h2>
    <p>Give Bopfin its own clean private URL like <code>https://bopfin.&lt;tailnet&gt;.ts.net</code> across your Mac, phone, and TV — with zero ports exposed to the internet.</p>
    <p><strong>1.</strong> Bind Bopfin to loopback only (CLI or Docker Compose):</p>
    ${commandLine(bopfinLocal)}
    <details><summary>Docker Compose (loopback + VA-API)</summary>
      <p>Bind strictly to <code>127.0.0.1:8096</code> so only Tailscale Serve can reach Bopfin.</p>
      ${commandLine(composeLocal)}
    </details>
    <p><strong>2.</strong> In <a href="https://login.tailscale.com/admin/services" target="_blank" rel="noopener noreferrer">Tailscale Admin → Services</a>, click <strong>Add service</strong> → name it <code>bopfin</code> with endpoint <code>tcp:443</code>.</p>
    <p><strong>3.</strong> Advertise Bopfin from your server, then click <strong>Approve</strong> next to your machine under <strong>Hosts</strong>:</p>
    ${commandLine(serveService)}
    ${commandLine('tailscale serve status')}`;
}

function content(): string {
  return `${options('Tailscale setup mode', 'tsmode', ['Dedicated URL (bopfin.ts.net)', 'Machine URL (1 command)'], mode)}
    <div class="card guide">${body()}
      <a class="btn primary" href="https://login.tailscale.com/admin/services" target="_blank" rel="noopener noreferrer">Open Tailscale Services ${icons.external}</a>
    </div>`;
}

export function docs(): string {
  return `<section class="subpage content setup">
    <h1>Private Access with <em>Tailscale</em></h1>
    <p>Stream movies &amp; music anywhere on your tailnet over automatic HTTPS — zero port forwarding, zero reverse-proxy config.</p>
    <ol class="steps"><li>Bind to 127.0.0.1</li><li>${icons.arrowRight}Add Tailscale Service</li><li>${icons.arrowRight}Run tailscale serve</li></ol>
    <div id="tailscale-docs">${content()}</div>
  </section>`;
}

export function switchTsMode(el: HTMLElement): void {
  mode = Number(el.dataset.index);
  update('#tailscale-docs', content());
}
