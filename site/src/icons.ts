const stroke = (paths: string, width = 1.75): string =>
  `<svg class="ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="${width}" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${paths}</svg>`;

export const icons = {
  github: `<svg class="ico" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path fill-rule="evenodd" clip-rule="evenodd" d="M12 2C6.477 2 2 6.484 2 12.017c0 4.425 2.865 8.18 6.839 9.504.5.092.682-.217.682-.483 0-.237-.008-.868-.013-1.703-2.782.605-3.369-1.343-3.369-1.343-.454-1.158-1.11-1.466-1.11-1.466-.908-.62.069-.608.069-.608 1.003.07 1.53 1.032 1.53 1.032.892 1.53 2.341 1.088 2.91.832.092-.647.35-1.088.636-1.338-2.22-.253-4.555-1.113-4.555-4.951 0-1.093.39-1.988 1.029-2.688-.103-.253-.446-1.272.098-2.65 0 0 .84-.27 2.75 1.026A9.564 9.564 0 0112 6.844c.85.004 1.705.115 2.504.337 1.909-1.296 2.747-1.027 2.747-1.027.546 1.379.202 2.398.1 2.651.64.7 1.028 1.595 1.028 2.688 0 3.848-2.339 4.695-4.566 4.943.359.309.678.92.678 1.855 0 1.338-.012 2.419-.012 2.747 0 .268.18.58.688.482A10.019 10.019 0 0022 12.017C22 6.484 17.522 2 12 2z"/></svg>`,
  heart: stroke('<path d="M12 21 3.5 12.4C-2 6.3 6.2-.6 12 5.4 17.8-.6 26 6.3 20.5 12.4Z" fill="currentColor"/>'),
  lock: stroke('<rect x="5" y="10" width="14" height="11" rx="3"/><path d="M8 10V7a4 4 0 0 1 8 0v3m-4 5v2"/>'),
  key: stroke('<path d="M9 12a6.5 6.5 0 1 1 3 3l-3 3H6v3H3v-3Z"/><circle cx="17" cy="7" r="1"/>'),
  sparkles: stroke('<path d="M10 3c1.5 8 2 8.5 10 10-8 1.5-8.5 2-10 10C8.5 15 8 14.5 1 13c7-1.5 7.5-2 9-10Zm9-2v6m-3-3h6M4 3v2M3 4h2"/>'),
  copy: stroke('<rect x="9" y="9" width="11" height="11" rx="2"/><path d="M5 15V6a2 2 0 0 1 2-2h9"/>'),
  check: stroke('<path d="M20 6 9 17l-5-5"/>', 2.25),
  cross: stroke('<path d="M18 6 6 18M6 6l12 12"/>', 2),
  plus: stroke('<path d="M12 5v14M5 12h14"/>', 2),
  arrowRight: stroke('<path d="M5 12h14M13 6l6 6-6 6"/>'),
  play: `<svg class="ico" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M7 4.5v15a1 1 0 0 0 1.5.86l12.5-7.5a1 1 0 0 0 0-1.72L8.5 3.64A1 1 0 0 0 7 4.5Z"/></svg>`,
  shuffle: stroke(
    '<path d="M3 7h3.5c2 0 3.8 1 4.9 2.7l1.2 1.9c1.1 1.7 2.9 2.7 4.9 2.7H21"/><path d="M3 17h3.5c1.3 0 2.5-.4 3.5-1.2M14.5 8.2c1-.8 2.2-1.2 3.5-1.2H21"/><path d="m18 4 3 3-3 3M18 14l3 3-3 3"/>',
  ),
  film: stroke(
    '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M8 4v16M16 4v16M3 9h5M3 15h5M16 9h5M16 15h5"/>',
    1.5,
  ),
  wave: stroke('<path d="M4 10v4M8 6v12M12 3v18M16 7v10M20 10v4"/>'),
  chip: stroke(
    '<rect x="7" y="7" width="10" height="10" rx="1.5"/><path d="M10 3v4M14 3v4M10 17v4M14 17v4M3 10h4M3 14h4M17 10h4M17 14h4"/>',
    1.5,
  ),
  bolt: stroke('<path d="M13 3 5 13.5h6L10 21l9-11h-6.5L13 3Z"/>', 1.5),
  light: stroke(
    '<circle cx="12" cy="12" r="4"/><path d="M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.5 1.5m11 11L19 19M5 19l1.5-1.5m11-11L19 5"/>',
  ),
  system: stroke('<rect x="2" y="4" width="20" height="14" rx="3"/><path d="M12 18v3m-4 0h8"/>'),
  dark: stroke('<path d="M21 13A9 9 0 0 1 11 3a9 9 0 1 0 10 10Z"/>'),
  terminal: stroke('<path d="m4 5 7 7-7 7m9-1h7" />', 2.3),
  download: stroke('<path d="M12 3v12m-5-5 5 5 5-5M4 15v4a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-4"/>', 2),
  next: stroke('<path d="M18 5v14M5 5l10 7-10 7Z" fill="currentColor"/>'),
  previous: stroke('<path d="M6 5v14M19 5 9 12l10 7Z" fill="currentColor"/>'),
  repeat: stroke('<path d="m17 2 4 4-4 4"/><path d="M3 11V9a3 3 0 0 1 3-3h15M7 22l-4-4 4-4"/><path d="M21 13v2a3 3 0 0 1-3 3H3"/>'),
  search: stroke('<circle cx="11" cy="11" r="7"/><path d="m20 20-4-4"/>', 2),
  star: `<svg class="ico" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="m12 2.6 2.9 5.9 6.5.9-4.7 4.6 1.1 6.4-5.8-3-5.8 3 1.1-6.4L2.6 9.4l6.5-.9Z"/></svg>`,
  favorite: stroke('<path d="M12 20.5 4.2 12.8a5 5 0 0 1 7.100-7.100l.7.7.7-.7a5 5 0 0 1 7.100 7.100Z"/>'),
  pause: stroke('<path d="M8 5v14M16 5v14"/>', 4),
  music: stroke(
    '<path d="M9 17V5l12-2v12M9 9l12-2"/><ellipse cx="6" cy="17" rx="3" ry="2.5"/><ellipse cx="18" cy="15" rx="3" ry="2.5"/>',
  ),
  compare: stroke('<path d="M3 7h18l-4-4M21 17H3l4 4"/>', 2),
  external: stroke('<path d="M5 19 19 5M7 5h12v12"/>', 2),
  arrowUp: stroke('<path d="M12 19V5M6 11l6-6 6 6"/>', 2.1),
};
