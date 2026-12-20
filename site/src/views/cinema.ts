import { FILMS } from '../data';
import { meter, update } from '../components';
import { icons } from '../icons';
import { esc, qs, type Actions } from '../lib/dom';

const scenes = ['ridge', 'signal', 'dunes', 'tides', 'afterglow'];
let selected = 0;
let timer: number | undefined;
function stop(): void {
  window.clearInterval(timer);
  timer = undefined;
}

function scene(i: number): string {
  return `<img src="/${scenes[i]}.svg" alt="" draggable="false">`;
}

function feature(): string {
  const playing = timer !== undefined;
  const { title, genre, year, minutes, mode, progress } = FILMS[selected];
  return `${scene(selected)}
    <div class="feature-text">
      <div class="badges"><span>4K HDR</span><span>${mode}</span></div>
      <h2>${esc(title)}</h2>
      <p>${year} &nbsp;·&nbsp; ${genre} &nbsp;·&nbsp; ${minutes >= 60 ? Math.floor(minutes / 60) + 'h ' : ''}${minutes % 60}m</p>
      <div class="resume">
        <button data-action="resume" class="btn" aria-label="${playing ? 'Pause' : 'Resume'} playback simulation">${playing ? icons.pause + ' Pause' : icons.play + (progress ? ' Resume' : ' Play')}</button>
        <span id="remaining" aria-live="off">${playing ? 'Preview · ' : ''}${Math.ceil(((100 - progress) * minutes) / 100)} min left</span>
      </div>
    </div>
    <button class="skip" data-action="next-film" aria-label="Next title">${icons.arrowRight}</button>`;
}

export function renderCinema(): string {
  stop();
  return `<div class="cinema">
    <div class="feature" aria-live="polite">${feature()}</div>
    <h3>Continue watching</h3>
    <div class="shelf">${FILMS.map(
      ({ title, progress }, i) => `
      <button data-action="film" data-index="${i}" aria-pressed="${selected === i}">
        <span>${scene(i)}${meter(progress, title + ' progress')}</span>${esc(title)}
      </button>`,
    ).join('')}
    </div>
  </div>`;
}

function select(index: number): void {
  stop();
  selected = index;
  update('.feature', feature());
  document
    .querySelectorAll<HTMLElement>('.shelf button')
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
    remaining.textContent = `Preview · ${Math.ceil(((100 - film.progress) * film.minutes) / 100)} min left`;
  }
  document.querySelectorAll<HTMLProgressElement>('.shelf progress')[FILMS.indexOf(film)].value =
    film.progress;
}
