const stroke = (paths: string, width = 1.75): string =>
  `<svg class="ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="${width}" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${paths}</svg>`;

export const icons = {
  github: `<svg class="ico" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path fill-rule="evenodd" clip-rule="evenodd" d="M12 2C6.477 2 2 6.484 2 12.017c0 4.425 2.865 8.18 6.839 9.504.5.092.682-.217.682-.483 0-.237-.008-.868-.013-1.703-2.782.605-3.369-1.343-3.369-1.343-.454-1.158-1.11-1.466-1.11-1.466-.908-.62.069-.608.069-.608 1.003.07 1.53 1.032 1.53 1.032.892 1.53 2.341 1.088 2.91.832.092-.647.35-1.088.636-1.338-2.22-.253-4.555-1.113-4.555-4.951 0-1.093.39-1.988 1.029-2.688-.103-.253-.446-1.272.098-2.65 0 0 .84-.27 2.75 1.026A9.564 9.564 0 0112 6.844c.85.004 1.705.115 2.504.337 1.909-1.296 2.747-1.027 2.747-1.027.546 1.379.202 2.398.1 2.651.64.7 1.028 1.595 1.028 2.688 0 3.848-2.339 4.695-4.566 4.943.359.309.678.92.678 1.855 0 1.338-.012 2.419-.012 2.747 0 .268.18.58.688.482A10.019 10.019 0 0022 12.017C22 6.484 17.522 2 12 2z"/></svg>`,
  copy: stroke('<rect x="9" y="9" width="11" height="11" rx="2"/><path d="M5 15V6a2 2 0 0 1 2-2h9"/>'),
  check: stroke('<path d="M20 6 9 17l-5-5"/>', 2.25),
  cross: stroke('<path d="M18 6 6 18M6 6l12 12"/>', 2),
  arrowRight: stroke('<path d="M5 12h14M13 6l6 6-6 6"/>'),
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
  music: stroke(
    '<path d="M9 17V5l12-2v12M9 9l12-2"/><ellipse cx="6" cy="17" rx="3" ry="2.5"/><ellipse cx="18" cy="15" rx="3" ry="2.5"/>',
  ),
  compare: stroke('<path d="M3 7h18l-4-4M21 17H3l4 4"/>', 2),
  external: stroke('<path d="M5 19 19 5M7 5h12v12"/>', 2),
  menu: stroke('<path d="M3 6h18M3 12h18M3 18h18"/>'),
  search: stroke('<circle cx="10.5" cy="10.5" r="7.5"/><path d="m16 16 5 5"/>'),
  shield: stroke('<path d="M12 2 4 5v6q0 7 8 11 8-4 8-11V5Z"/><path d="m9 12 2 2 4-4"/>'),
  code: stroke('<path d="m7 7-5 5 5 5m10 0 5-5-5-5M14 4l-4 16"/>'),
  book: stroke('<path d="M12 6Q7 3 2 5v14q5-2 10 1 5-3 10-1V5q-5-2-10 1v14"/>'),
  star: stroke('<path fill="currentColor" d="m12 2 3 6 7 1-5 5 1 7-6-3-6 3 1-7-5-5 7-1Z"/>'),
  apple: '<svg class="ico" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M12 6c0-2.7 2-5 5-5-.1 2.7-2.4 5-5 5Zm.1 1.3C10 7 9.5 6 7.5 6 4 6 2 9.4 2.8 14c.6 3.4 3.5 8.5 6 8.5 1.1 0 2-1 3.6-1s2.2 1 3.8 1c2.1 0 4.5-4.2 5-6a5.4 5.4 0 0 1-.6-9.3C18 4.5 14.6 6 12.1 7.3Z"/></svg>',
  windows: '<svg class="ico" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M2 3.8 10.5 2.6V11H2ZM12 2.4 22 1v10H12ZM2 12.5h8.5v8.4L2 19.7ZM12 12.5h10V23l-10-1.8Z"/></svg>',
  docker: stroke('<path d="M2 12h14q2 0 2-4 2 0 2 2h3q-1 3-4 3-2 7-10 7-6 0-7-8ZM4 12V9h12v3M7 12V6h6v6m-3 0V3h3v3"/>',1.4),
  arrowUp: stroke('<path d="M12 19V5M6 11l6-6 6 6"/>', 2.1),
  tag: stroke('<path d="M7.5 7.5h.01M3 6v5.172a2 2 0 0 0 .586 1.414l7.71 7.71a2.41 2.41 0 0 0 3.408 0l5.592-5.592a2.41 2.41 0 0 0 0-3.408l-7.71-7.71A2 2 0 0 0 11.172 3H6a3 3 0 0 0-3 3Z"/>', 1.8),
  airplay: stroke('<path d="M5 17H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2h-1"/><path d="m12 15 5 6H7Z"/>', 1.75),
  tv: stroke('<rect x="2" y="5" width="20" height="13" rx="2"/><path d="M8 21h8M12 18v3"/>', 1.75),
};
