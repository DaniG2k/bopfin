import { meter, options, update } from '../components';
import { HARDWARE } from '../data';
import { icons } from '../icons';

let profile = 0;

function panel(): string {
  const { name, api, streams, cpu, fps } = HARDWARE[profile];
  return `${options(
    'Hardware',
    'hardware',
    HARDWARE.map((hw) => `${hw.name} (${hw.api})`),
    profile,
  )}
    <div class="encoder" aria-live="polite">
      ${icons.chip}<h2>${name} · ${api}</h2><p>4K HDR → 1080p H.264</p>
      <div class="readings">${[
        [streams, 'Concurrent 4K streams', 6],
        [cpu, 'CPU load', 100],
        [fps, 'Frames per second', 150],
      ]
        .map(
          ([n, label, max]) =>
            `<div><strong>${n}${max === 100 ? '%' : ''}</strong>${label}${meter((Number(n) * 100) / Number(max), String(label))}</div>`,
        )
        .join('')}</div>
      <small>Example profiles · Actual performance depends on your hardware.</small>
    </div>`;
}

export function renderTranscode(): string {
  return `<div id="transcode">${panel()}</div>`;
}

export function switchHardware(el: HTMLElement): void {
  profile = Number(el.dataset.index);
  update('#transcode', panel());
}
