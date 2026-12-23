import { FILMS, type FilmItem } from '../data';
import { poster, still } from '../artwork';
import { meter, pill, update } from '../components';
import { icons } from '../icons';
import { esc, qs, type Actions } from '../lib/dom';

let selected = 0;
let timer: number | undefined;
const favorites = new Set<string>();

function stop(): void {
  window.clearInterval(timer);
  timer = undefined;
}

function runtime(minutes: number): string {
  const hours = Math.floor(minutes / 60);
  return `${hours ? hours + 'h ' : ''}${minutes % 60}m`;
}

const remaining = ({ minutes, progress }: FilmItem): string =>
  `${runtime(Math.ceil(((100 - progress) * minutes) / 100))} left`;

function feature(): string {
  const playing = timer !== undefined;
  const film = FILMS[selected];
  const { id, title, eyebrow, year, minutes, progress, rating, pills, overview } = film;
  const started = playing || progress > 0;
  const label = playing ? 'Pause' : started ? 'Resume' : 'Play';
  const liked = favorites.has(id);
  return `${still(id)}
    <div class="feature-text">
      <p class="feature-eyebrow">${esc(eyebrow)}</p>
      <h2>${esc(title)}</h2>
      <div class="feature-meta">
        ${rating ? `<span class="feature-rating">${icons.star}${rating.toFixed(1)}</span>` : ''}
        <span>${year}</span><span>${runtime(minutes)}</span>
        <span class="pills">${pills.map((label) => pill(label)).join('')}</span>
      </div>
      <p class="feature-overview">${esc(overview)}</p>
      <div class="feature-progress" ${started ? '' : 'hidden'}>${meter(progress, title + ' progress')}<span id="remaining" aria-live="off">${remaining(film)}</span></div>
      <div class="feature-actions">
        <button type="button" data-action="resume" class="btn primary" aria-label="${label} playback simulation">${playing ? icons.pause : icons.play} ${label}</button>
        <button type="button" class="icon-btn ring favorite" data-action="like-film" aria-pressed="${liked}" aria-label="Favorite ${esc(title)}" title="Favorite">${icons.favorite}</button>
        <button type="button" class="icon-btn ring" data-action="next-film" aria-label="Next title" title="Next title">${icons.arrowRight}</button>
      </div>
    </div>`;
}

function posterCard(film: FilmItem, i: number): string {
  return `<button type="button" class="poster-btn" data-action="film" data-index="${i}" aria-pressed="${selected === i}">
    <span class="poster-frame">${poster(film.id)}${meter(film.progress, film.title + ' progress')}</span>
    <span class="poster-title">${esc(film.title)}</span>
    <span class="poster-sub">${film.year} · ${runtime(film.minutes)}</span>
  </button>`;
}

export function renderCinema(): string {
  stop();
  return `<div class="cinema">
    <div class="feature" aria-live="polite">${feature()}</div>
    <h3 class="shelf-title">Recently Added</h3>
    <div class="rail poster-rail">${FILMS.map(posterCard).join('')}</div>
  </div>`;
}

/** Redraw the hero. Only a new title plays the transition; pressing its buttons must not flash it. */
function redraw(changed = false): void {
  qs('.feature')!.classList.toggle('changed', changed);
  update('.feature', feature());
}

function select(index: number): void {
  stop();
  selected = index;
  redraw(true);
  document
    .querySelectorAll<HTMLElement>('.poster-rail .poster-btn')
    .forEach((el, i) => el.setAttribute('aria-pressed', String(selected === i)));
}

export const cinemaActions: Actions = {
  film: (el) => select(Number(el.dataset.index)),
  'next-film': () => select((selected + 1) % FILMS.length),
  'like-film': () => {
    const { id } = FILMS[selected];
    if (!favorites.delete(id)) favorites.add(id);
    redraw();
  },
  resume: () => {
    if (timer === undefined) timer = window.setInterval(tickCinema, 1000);
    else stop();
    redraw();
  },
};

// Accelerated progress simulation. No video or external media is loaded.
function tickCinema(): void {
  const label = qs('#remaining');
  if (!label) {
    stop();
    return;
  }
  const film = FILMS[selected];
  film.progress = (film.progress + 1) % 100;
  document
    .querySelectorAll<HTMLProgressElement>(
      `.feature-progress progress, .poster-btn[data-index="${selected}"] progress`,
    )
    .forEach((bar) => {
      bar.value = film.progress;
    });
  if (film.progress) label.textContent = remaining(film);
  else select((selected + 1) % FILMS.length);
}
