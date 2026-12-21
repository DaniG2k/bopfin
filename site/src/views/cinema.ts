import { FILMS, type FilmItem } from '../data';
import { meter, update } from '../components';
import { icons } from '../icons';
import { esc, qs, type Actions } from '../lib/dom';

let selected = 0;
let timer: number | undefined;

function stop(): void {
  window.clearInterval(timer);
  timer = undefined;
}

function posterArtwork(id: string): string {
  switch (id) {
    case 'orbital':
      return `<svg class="poster-art" viewBox="0 0 240 360" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
        <defs>
          <linearGradient id="p-orb-bg" x1="0" y1="0" x2="1" y2="1"><stop offset="0%" stop-color="#111938"/><stop offset="55%" stop-color="#29245e"/><stop offset="100%" stop-color="#0d1024"/></linearGradient>
          <radialGradient id="p-orb-pl" cx="35%" cy="35%" r="65%"><stop offset="0%" stop-color="#7ef0e8"/><stop offset="50%" stop-color="#4e74e8"/><stop offset="100%" stop-color="#1c194f"/></radialGradient>
        </defs>
        <rect width="240" height="360" fill="url(#p-orb-bg)"/>
        <circle cx="46" cy="42" r="1.6" fill="#fff" opacity=".8"/><circle cx="192" cy="58" r="1.2" fill="#9deeff" opacity=".7"/><circle cx="154" cy="28" r="1.4" fill="#fff" opacity=".6"/><circle cx="28" cy="116" r="1" fill="#fff" opacity=".5"/><circle cx="212" cy="128" r="1.5" fill="#d9c6ff" opacity=".7"/>
        <ellipse cx="122" cy="148" rx="112" ry="26" transform="rotate(-18 122 148)" fill="none" stroke="#8de8ff" stroke-opacity=".42" stroke-width="5"/>
        <circle cx="122" cy="148" r="56" fill="url(#p-orb-pl)"/>
        <ellipse cx="122" cy="148" rx="112" ry="26" transform="rotate(-18 122 148)" fill="none" stroke="#c8f7ff" stroke-opacity=".85" stroke-width="2" stroke-dasharray="150 220"/>
        <circle cx="182" cy="108" r="9" fill="#ffd6a5"/>
        <path d="M0 260 Q120 225 240 265 L240 360 L0 360Z" fill="#090c1c" opacity=".85"/>
      </svg>`;
    case 'velvet':
      return `<svg class="poster-art" viewBox="0 0 240 360" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
        <defs>
          <linearGradient id="p-vel-bg" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#2a0d1c"/><stop offset="52%" stop-color="#611937"/><stop offset="100%" stop-color="#140912"/></linearGradient>
          <radialGradient id="p-vel-glow" cx="50%" cy="46%" r="48%"><stop offset="0%" stop-color="#ffb87a" stop-opacity=".75"/><stop offset="100%" stop-color="#611937" stop-opacity="0"/></radialGradient>
        </defs>
        <rect width="240" height="360" fill="url(#p-vel-bg)"/>
        <rect width="240" height="360" fill="url(#p-vel-glow)"/>
        <rect x="20" y="130" width="38" height="140" fill="#180a16"/><rect x="66" y="96" width="44" height="174" fill="#1f0d1b"/><rect x="132" y="112" width="48" height="158" fill="#180a16"/><rect x="186" y="140" width="36" height="130" fill="#220f1e"/>
        <path d="M0 248 L240 210 L240 226 L0 264Z" fill="#ff748f" opacity=".82"/>
        <path d="M0 258 L240 220 L240 228 L0 266Z" fill="#ffe6b5" opacity=".9"/>
        <g stroke="#fff" stroke-opacity=".22" stroke-width="1.2"><line x1="36" y1="30" x2="26" y2="95"/><line x1="94" y1="18" x2="84" y2="80"/><line x1="162" y1="40" x2="152" y2="104"/><line x1="204" y1="24" x2="194" y2="86"/></g>
        <path d="M0 262 H240 V360 H0Z" fill="#110710" opacity=".92"/>
      </svg>`;
    case 'kyoto':
      return `<svg class="poster-art" viewBox="0 0 240 360" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
        <defs>
          <linearGradient id="p-kyo-bg" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#2c1614"/><stop offset="50%" stop-color="#9e3d28"/><stop offset="100%" stop-color="#1d1112"/></linearGradient>
          <radialGradient id="p-kyo-sun" cx="50%" cy="38%" r="36%"><stop offset="0%" stop-color="#ffe7ad"/><stop offset="65%" stop-color="#ff9957"/><stop offset="100%" stop-color="#ff9957" stop-opacity="0"/></radialGradient>
        </defs>
        <rect width="240" height="360" fill="url(#p-kyo-bg)"/>
        <circle cx="120" cy="138" r="64" fill="url(#p-kyo-sun)"/>
        <path d="M52 178 Q120 156 188 178 L178 190 Q120 174 62 190Z" fill="#210e0e"/>
        <rect x="82" y="186" width="12" height="90" fill="#210e0e"/><rect x="146" y="186" width="12" height="90" fill="#210e0e"/>
        <rect x="74" y="204" width="92" height="9" rx="3" fill="#210e0e"/>
        <ellipse cx="120" cy="228" rx="14" ry="18" fill="#ffd98a"/><ellipse cx="120" cy="228" rx="9" ry="13" fill="#fff6d6"/>
        <path d="M0 264 Q75 244 150 262 T240 256 V360 H0Z" fill="#170c0d" opacity=".92"/>
      </svg>`;
    case 'solstice':
      return `<svg class="poster-art" viewBox="0 0 240 360" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
        <defs>
          <linearGradient id="p-sol-bg" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#112b42"/><stop offset="55%" stop-color="#1d6d7a"/><stop offset="100%" stop-color="#0d1f30"/></linearGradient>
        </defs>
        <rect width="240" height="360" fill="url(#p-sol-bg)"/>
        <path d="M0 105 Q60 68 125 96 T240 78 L240 130 Q170 150 110 128 T0 144Z" fill="#7ff2da" opacity=".28"/>
        <circle cx="120" cy="176" r="44" fill="#fff3c4" opacity=".92"/>
        <polygon points="0,235 88,162 154,235" fill="#133a4f"/>
        <polygon points="104,235 178,150 240,224 240,235" fill="#0d2a3d"/>
        <rect x="114" y="148" width="12" height="62" fill="#f8fafc"/><polygon points="110,148 120,134 130,148" fill="#ff7d6b"/>
        <path d="M120 144 L240 112 L240 156Z" fill="#fff7cc" opacity=".3"/>
        <rect y="234" width="240" height="126" fill="#0a1826" opacity=".9"/>
      </svg>`;
    default:
      return `<svg class="poster-art" viewBox="0 0 240 360" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
        <defs>
          <linearGradient id="p-aur-bg" x1="0" y1="0" x2="1" y2="1"><stop offset="0%" stop-color="#141436"/><stop offset="52%" stop-color="#372973"/><stop offset="100%" stop-color="#0f1530"/></linearGradient>
        </defs>
        <rect width="240" height="360" fill="url(#p-aur-bg)"/>
        <path d="M-10 118 Q62 52 130 98 T250 68 L250 142 Q170 176 105 138 T-10 166Z" fill="#70f0d8" opacity=".46"/>
        <path d="M-10 150 Q78 96 150 136 T250 108 L250 168 Q170 198 112 168 T-10 192Z" fill="#a88cff" opacity=".42"/>
        <path d="M68 242 A52 52 0 0 1 172 242Z" fill="#171636" stroke="#a6b5ff" stroke-opacity=".55" stroke-width="2"/>
        <circle cx="120" cy="212" r="14" fill="#d9e4ff" opacity=".85"/>
        <path d="M0 242 L68 214 L132 242 L192 204 L240 236 V360 H0Z" fill="#0c0e24" opacity=".92"/>
      </svg>`;
  }
}

function backdropArt(id: string): string {
  switch (id) {
    case 'orbital':
      return `<svg class="hero-art" viewBox="0 0 960 360" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
        <defs>
          <linearGradient id="b-orb" x1="0" y1="0" x2="1" y2="1"><stop offset="0%" stop-color="#0d122b"/><stop offset="55%" stop-color="#242058"/><stop offset="100%" stop-color="#0e1b3c"/></linearGradient>
          <radialGradient id="b-orb-p" cx="35%" cy="35%" r="65%"><stop offset="0%" stop-color="#8cf4eb"/><stop offset="52%" stop-color="#4e74e8"/><stop offset="100%" stop-color="#191647"/></radialGradient>
        </defs>
        <rect width="960" height="360" fill="url(#b-orb)"/>
        <circle cx="520" cy="64" r="2" fill="#fff" opacity=".8"/><circle cx="640" cy="42" r="1.6" fill="#9deeff" opacity=".7"/><circle cx="842" cy="84" r="2.2" fill="#fff" opacity=".8"/><circle cx="760" cy="296" r="1.8" fill="#d8c8ff" opacity=".6"/><circle cx="480" cy="240" r="1.4" fill="#fff" opacity=".5"/>
        <ellipse cx="705" cy="182" rx="235" ry="52" transform="rotate(-15 705 182)" fill="none" stroke="#8de8ff" stroke-opacity=".38" stroke-width="9"/>
        <circle cx="705" cy="182" r="112" fill="url(#b-orb-p)"/>
        <ellipse cx="705" cy="182" rx="235" ry="52" transform="rotate(-15 705 182)" fill="none" stroke="#d5f9ff" stroke-opacity=".85" stroke-width="3" stroke-dasharray="280 440"/>
        <circle cx="835" cy="108" r="18" fill="#ffd6a5"/>
      </svg>`;
    case 'velvet':
      return `<svg class="hero-art" viewBox="0 0 960 360" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
        <defs>
          <linearGradient id="b-vel" x1="0" y1="0" x2="1" y2="1"><stop offset="0%" stop-color="#1d0914"/><stop offset="55%" stop-color="#5d1835"/><stop offset="100%" stop-color="#1d0c1c"/></linearGradient>
          <radialGradient id="b-vel-g" cx="72%" cy="48%" r="42%"><stop offset="0%" stop-color="#ffbe7d" stop-opacity=".68"/><stop offset="100%" stop-color="#5d1835" stop-opacity="0"/></radialGradient>
        </defs>
        <rect width="960" height="360" fill="url(#b-vel)"/><rect width="960" height="360" fill="url(#b-vel-g)"/>
        <rect x="470" y="110" width="76" height="250" fill="#170914"/><rect x="562" y="68" width="90" height="292" fill="#210d1b"/><rect x="676" y="96" width="102" height="264" fill="#170914"/><rect x="794" y="132" width="110" height="228" fill="#220e1e"/>
        <path d="M360 278 L960 198 L960 218 L360 298Z" fill="#ff6685" opacity=".82"/>
        <path d="M360 290 L960 210 L960 220 L360 300Z" fill="#ffe9bd" opacity=".92"/>
      </svg>`;
    case 'kyoto':
      return `<svg class="hero-art" viewBox="0 0 960 360" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
        <defs>
          <linearGradient id="b-kyo" x1="0" y1="0" x2="1" y2="1"><stop offset="0%" stop-color="#221110"/><stop offset="58%" stop-color="#963925"/><stop offset="100%" stop-color="#2e1512"/></linearGradient>
          <radialGradient id="b-kyo-s" cx="72%" cy="44%" r="36%"><stop offset="0%" stop-color="#ffebb5"/><stop offset="62%" stop-color="#ff9957"/><stop offset="100%" stop-color="#ff9957" stop-opacity="0"/></radialGradient>
        </defs>
        <rect width="960" height="360" fill="url(#b-kyo)"/><circle cx="700" cy="162" r="130" fill="url(#b-kyo-s)"/>
        <path d="M555 210 Q700 176 845 210 L828 230 Q700 202 572 230Z" fill="#210e0e"/>
        <rect x="615" y="220" width="22" height="140" fill="#210e0e"/><rect x="763" y="220" width="22" height="140" fill="#210e0e"/>
        <rect x="598" y="252" width="204" height="16" rx="4" fill="#210e0e"/>
        <ellipse cx="700" cy="282" rx="22" ry="28" fill="#ffdd94"/><ellipse cx="700" cy="282" rx="13" ry="18" fill="#fff6d6"/>
      </svg>`;
    case 'solstice':
      return `<svg class="hero-art" viewBox="0 0 960 360" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
        <defs>
          <linearGradient id="b-sol" x1="0" y1="0" x2="1" y2="1"><stop offset="0%" stop-color="#0c2033"/><stop offset="55%" stop-color="#196674"/><stop offset="100%" stop-color="#0d2236"/></linearGradient>
        </defs>
        <rect width="960" height="360" fill="url(#b-sol)"/>
        <path d="M350 96 Q520 34 690 88 T960 58 L960 144 Q790 176 620 132 T350 162Z" fill="#7ff2da" opacity=".28"/>
        <circle cx="715" cy="196" r="78" fill="#fff3c4" opacity=".9"/>
        <polygon points="410,360 610,165 780,360" fill="#12394e"/><polygon points="660,360 835,148 960,295 960,360" fill="#0d2a3d"/>
        <rect x="706" y="156" width="18" height="118" fill="#f8fafc"/><polygon points="700,156 715,134 730,156" fill="#ff7d6b"/>
        <path d="M715 148 L960 94 L960 176Z" fill="#fff7cc" opacity=".28"/>
      </svg>`;
    default:
      return `<svg class="hero-art" viewBox="0 0 960 360" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
        <defs>
          <linearGradient id="b-aur" x1="0" y1="0" x2="1" y2="1"><stop offset="0%" stop-color="#121231"/><stop offset="52%" stop-color="#362870"/><stop offset="100%" stop-color="#0f1530"/></linearGradient>
        </defs>
        <rect width="960" height="360" fill="url(#b-aur)"/>
        <path d="M320 112 Q510 18 680 96 T960 52 L960 156 Q770 202 610 142 T320 188Z" fill="#70f0d8" opacity=".45"/>
        <path d="M320 158 Q540 82 720 146 T960 104 L960 198 Q780 236 620 192 T320 226Z" fill="#a88cff" opacity=".4"/>
        <path d="M624 300 A86 86 0 0 1 796 300Z" fill="#18173a" stroke="#a6b5ff" stroke-opacity=".6" stroke-width="3"/>
        <circle cx="710" cy="250" r="24" fill="#d9e4ff" opacity=".88"/>
        <path d="M360 360 L540 244 L676 300 L824 218 L960 288 V360Z" fill="#0c0e24" opacity=".92"/>
      </svg>`;
  }
}

function feature(): string {
  const playing = timer !== undefined;
  const film = FILMS[selected];
  const { id, title, genre, year, minutes, mode, progress, rating, tagline } = film;
  const runtime = `${minutes >= 60 ? Math.floor(minutes / 60) + 'h ' : ''}${minutes % 60}m`;
  return `${backdropArt(id)}
    <div class="feature-text">
      <div class="badges">
        <span>4K HDR</span>
        <span>${mode}</span>
        <span class="badge-star">★ ${rating}</span>
      </div>
      <h2>${esc(title)}</h2>
      <p class="feature-meta">${year} &nbsp;·&nbsp; ${genre} &nbsp;·&nbsp; ${runtime}</p>
      <p class="feature-tagline">${esc(tagline)}</p>
      <div class="resume">
        <button data-action="resume" class="btn" aria-label="${playing ? 'Pause' : 'Resume'} playback simulation">${playing ? icons.pause + ' Pause' : icons.play + (progress ? ' Resume' : ' Play')}</button>
        <span id="remaining" aria-live="off">${playing ? 'Playing · ' : ''}${Math.ceil(((100 - progress) * minutes) / 100)} min left</span>
      </div>
    </div>
    <button class="skip" data-action="next-film" aria-label="Next title">${icons.arrowRight}</button>`;
}

function posterCard(film: FilmItem, i: number): string {
  return `<button class="poster-btn" data-action="film" data-index="${i}" aria-pressed="${selected === i}">
    <span class="poster-frame">
      ${posterArtwork(film.id)}
      <span class="poster-top">
        <span class="poster-kind">${film.kind}</span>
        <span class="poster-rate">★ ${film.rating}</span>
      </span>
      <span class="poster-overlay">
        <span class="poster-play">${icons.play}</span>
      </span>
      ${meter(film.progress, film.title + ' progress')}
    </span>
    <span class="poster-title">${esc(film.title)}</span>
    <span class="poster-sub">${film.year} · ${film.genre.split(' · ')[0]}</span>
  </button>`;
}

export function renderCinema(): string {
  stop();
  return `<div class="cinema">
    <div class="feature" aria-live="polite">${feature()}</div>
    <div class="shelf-head">
      <h3>Continue Watching &amp; Library</h3>
      <span class="shelf-hint">Auto posters · Instant direct play</span>
    </div>
    <div class="poster-grid">${FILMS.map((film, i) => posterCard(film, i)).join('')}</div>
  </div>`;
}

function select(index: number): void {
  stop();
  selected = index;
  update('.feature', feature());
  document
    .querySelectorAll<HTMLElement>('.poster-grid .poster-btn')
    .forEach((el, i) => el.setAttribute('aria-pressed', String(selected === i)));
}

export const cinemaActions: Actions = {
  film: (el) => select(Number(el.dataset.index)),
  'next-film': () => select((selected + 1) % FILMS.length),
  resume: () => {
    if (timer === undefined) timer = window.setInterval(tickCinema, 1000);
    else stop();
    update('.feature', feature());
  },
};

// Accelerated progress simulation. No video or external media is loaded.
function tickCinema(): void {
  const remaining = qs('#remaining');
  if (!remaining) {
    stop();
    return;
  }
  const film = FILMS[selected];
  film.progress += 1;
  if (film.progress >= 100) {
    film.progress = 0;
    select((selected + 1) % FILMS.length);
  } else {
    remaining.textContent = `Playing · ${Math.ceil(((100 - film.progress) * film.minutes) / 100)} min left`;
  }
  const bar = document.querySelectorAll<HTMLProgressElement>('.poster-grid progress')[FILMS.indexOf(film)];
  if (bar) bar.value = film.progress;
}
