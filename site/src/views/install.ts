import { GITHUB_URL, INSTALL_COMMAND } from '../data';
import { commandLine, options, update } from '../components';
import { icons } from '../icons';

const windows = String.raw`Invoke-WebRequest https://bopfin.com/install.ps1 -OutFile .\install.ps1
.\install.ps1`;
const compose = `services:
  bopfin:
    build: ${GITHUB_URL}.git
    ports: ["127.0.0.1:8096:8096"]
    volumes:
      - bopfin_data:/data
      - /media:/media:ro
volumes:
  bopfin_data: {}`;
const desktop = String.raw`docker build -t bopfin ${GITHUB_URL}.git
docker run -d --name bopfin -p 127.0.0.1:8096:8096 -v bopfin_data:/data -v "C:\Media:/media:ro" bopfin`;

let os = 0;
function steps(): string {
  switch (os) {
    case 1:
      return `<h3>Ubuntu / Linux</h3>
        <p>On Linux with systemd, Bopfin starts on all interfaces. Use a trusted network or <a href="https://docs.bopfin.com/tailscale#loopback">set up loopback first</a>. Without systemd, run <code>bopfin serve --bind 127.0.0.1:8096</code>.</p>
        ${commandLine(INSTALL_COMMAND)}
        ${commandLine('systemctl status bopfin.service')}
        <p>For VA-API or QSV, install FFmpeg and GPU drivers. Check access to <code>/dev/dri</code>.</p>
        <details><summary>Docker Compose</summary>
          <p>Save as compose.yaml and adjust the /media mount.</p>
          ${commandLine(compose)}${commandLine('docker compose up -d')}
        </details>`;
    case 2:
      return `<h3>Windows · PowerShell</h3>
        <p>The <a href="/install.ps1">PowerShell installer</a> builds from source with Git, Bun, Rust and the Visual Studio C++ build tools.</p>
        ${commandLine(windows)}
        ${commandLine('bopfin.exe serve --bind 127.0.0.1:8096')}
        <details><summary>Docker Desktop</summary>
          <p>Replace C:\\Media with your library folder.</p>${commandLine(desktop)}
        </details>`;
    default:
      return `<h3>macOS · Terminal</h3>
        <p>Install Bopfin, then start your server.</p>
        ${commandLine(INSTALL_COMMAND)}
        ${commandLine('bopfin serve --bind 127.0.0.1:8096')}
        <p>With FFmpeg installed, VideoToolbox is enabled automatically on supported Macs.</p>`;
  }
}

function instructions(): string {
  return `${options('Operating system', 'os', ['macOS', 'Ubuntu / Linux', 'Windows'], os)}
    <div class="card guide">${steps()}
      <a class="btn primary" href="http://localhost:8096" target="_blank" rel="noopener">Open localhost:8096 ${icons.external}</a>
    </div>`;
}

export function quickstart(): string {
  return `<section class="subpage content setup">
    <h2 class="subhead">Quick <em>Start</em></h2>
    <ol class="steps"><li>Install</li><li>${icons.arrowRight}Add media folders</li><li>${icons.arrowRight}Press play</li></ol>
    <div id="install">${instructions()}</div></section>`;
}

export function switchOS(el: HTMLElement): void {
  os = Number(el.dataset.index);
  update('#install', instructions());
}
