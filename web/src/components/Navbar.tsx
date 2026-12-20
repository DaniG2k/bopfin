import { useId } from "react";
import { Clapperboard, House, LogOut, Monitor, Moon, Music, Search, Settings, ShieldCheck, Sun, Tv, type LucideIcon } from "lucide-react";
import { BODY, BUBBLES, FIN, SHADE, STREAKS } from "../lib/shark";
import { formatCount, initials } from "../lib/format";
import { IS_MAC, useScrolled } from "../lib/hooks";
import { Link, navigate, routes, useRoute } from "../lib/router";
import { useAuth } from "../context/AuthContext";
import { useTheme } from "../context/ThemeContext";
import { GlidePill } from "./GlidePill";
import { Dropdown, MenuItem, Spinner, cx } from "./ui";

const LINKS: { to: string; label: string; icon: LucideIcon; match: (path: string) => boolean }[] = [
  { to: routes.home, label: "Home", icon: House, match: (path) => path === "/" },
  { to: routes.movies, label: "Movies", icon: Clapperboard, match: (path) => path.startsWith("/movies") },
  { to: routes.shows, label: "TV Shows", icon: Tv, match: (path) => path.startsWith("/shows") },
  { to: routes.music, label: "Music", icon: Music, match: (path) => path.startsWith("/music") },
];

/** `compact` drops the wordmark on phones so the primary links always fit. */
export function BopfinLogo({ className, compact = false }: { className?: string; compact?: boolean }) {
  const uid = useId().replace(/:/g, "");
  const grad = `shark-grad-${uid}`;
  const shade = `shark-shade-${uid}`;
  return (
    <span className={cx("brand", className)}>
      <svg className="shark-mark size-[1.3em]" viewBox="0 0 512 512" fill="none" aria-hidden focusable="false">
        <defs>
          <linearGradient id={grad} gradientUnits="userSpaceOnUse" x1="37" y1="301" x2="400" y2="61">
            <stop offset="0" stopColor="#5b4df0" />
            <stop offset=".5" stopColor="#38a9e8" />
            <stop offset="1" stopColor="#34d399" />
          </linearGradient>
          <linearGradient id={shade} gradientUnits="userSpaceOnUse" x1="120" y1="360" x2="300" y2="100">
            <stop offset="0" stopColor="#4435c3" stopOpacity=".17" />
            <stop offset=".28" stopColor="#4435c3" stopOpacity=".32" />
            <stop offset=".52" stopColor="#4435c3" stopOpacity=".32" />
            <stop offset=".78" stopColor="#4435c3" stopOpacity=".15" />
            <stop offset="1" stopColor="#4435c3" stopOpacity="0" />
          </linearGradient>
        </defs>
        <g className="shark-water">
          {STREAKS.map(([key, d]) => (
            <path key={key} className={`shark-streak shark-streak-${key}`} pathLength={100} d={d} />
          ))}
          {BUBBLES.map(([key, cxPos, cyPos, r]) => (
            <circle key={key} className={`shark-bubble shark-bubble-${key}`} cx={cxPos} cy={cyPos} r={r} />
          ))}
        </g>
        <g className="shark-swim">
          <path className="shark-body" fill={`url(#${grad})`} d={BODY} />
          <path className="shark-fin" fill={`url(#${grad})`} d={FIN} />
          <path className="shark-shade" fill={`url(#${shade})`} d={SHADE} />
        </g>
      </svg>
      <span className={compact ? "hidden sm:inline" : undefined}>bopfin</span>
    </span>
  );
}

const THEMES = [
  { id: "light", name: "Light", icon: Sun },
  { id: "system", name: "System", icon: Monitor },
  { id: "dark", name: "Dark", icon: Moon },
] as const;

export function ThemeSwitcher() {
  const { theme, setTheme } = useTheme();
  return (
    <div className="switch theme" role="group" aria-label="Theme" data-active={theme}>
      <span className="theme-thumb" aria-hidden />
      {THEMES.map(({ id, name, icon: Icon }) => (
        <button key={id} type="button" aria-pressed={theme === id} aria-label={name} title={name} onClick={() => setTheme(id)}>
          <Icon aria-hidden />
        </button>
      ))}
    </div>
  );
}

export function Navbar({ onSearch }: { onSearch: () => void }) {
  const route = useRoute();
  const scrolled = useScrolled(12);
  const { user, isAdmin, scan, system, logout } = useAuth();
  const onSettings = route.path.startsWith("/settings");

  return (
    <header
      className={cx(
        "fixed inset-x-0 top-0 z-40 h-16 transition-[background-color,border-color,backdrop-filter] duration-300",
        scrolled ? "glass border-b border-edge" : "border-b border-transparent bg-paper/85 backdrop-blur-xl",
      )}
    >
      <div className="flex h-full items-center gap-0.5 px-1 min-[360px]:gap-2 min-[360px]:px-2 sm:gap-3 sm:px-4 lg:gap-6 lg:px-12">
        <Link to={routes.home} className="shrink-0 cursor-pointer" aria-label={`${system?.server_name ?? "Bopfin"} home`}>
          <BopfinLogo compact className="text-[22px] sm:text-[33px]" />
        </Link>

        <nav className="primary-nav no-scrollbar relative flex min-w-0 flex-1 items-center justify-center-safe overflow-x-auto sm:gap-1 xl:gap-3" aria-label="Primary">
          <GlidePill value={route.path} />
          {LINKS.map(({ to, label, icon: Icon, match }) => {
            const active = match(route.path);
            return (
              <Link
                key={to}
                to={to}
                aria-current={active ? "page" : undefined}
                aria-label={label}
                className="nav-link"
              >
                <Icon className="size-[18px] lg:hidden" aria-hidden />
                <span className="hidden lg:inline">{label}</span>
              </Link>
            );
          })}
        </nav>

        <div className="flex shrink-0 items-center gap-0.5 sm:gap-1 xl:gap-2">
          <ThemeSwitcher />
          {scan?.scanning && (
            <Link
              to={routes.settings}
              className="flex cursor-pointer items-center gap-1 rounded-full border border-green/30 bg-mint px-2 py-1 text-xs font-semibold text-green max-sm:absolute max-sm:top-14 max-sm:right-2"
              title={scan.current_path ?? "Library scan in progress"}
              aria-live="polite"
            >
              <Spinner className="size-3.5" />
              <span className="hidden xl:inline">Scanning</span>
              <span className="font-mono tabular-nums">{formatCount(scan.files_scanned)}</span>
            </Link>
          )}

          <button
            type="button"
            onClick={onSearch}
            className="flex h-8 cursor-pointer items-center gap-2 rounded-full border border-edge bg-card px-1.5 sm:h-9 sm:px-3 text-sm text-muted transition hover:border-accent hover:bg-lilac hover:text-violet"
            aria-label="Search"
            aria-keyshortcuts={IS_MAC ? "Meta+K" : "Control+K"}
          >
            <Search className="size-4" aria-hidden />
            <span className="hidden xl:inline">Search</span>
            <kbd className="hidden rounded border border-edge bg-soft px-1.5 py-px font-mono text-[10px] text-muted lg:inline">{IS_MAC ? "⌘K" : "Ctrl K"}</kbd>
          </button>

          <Link to={routes.settings} className={cx("icon-btn hidden cursor-pointer sm:inline-flex", onSettings && "bg-lilac text-violet")} aria-label="Settings" title="Settings">
            <Settings className="size-[18px]" aria-hidden />
          </Link>

          {user && (
            <Dropdown
              panelClassName="w-60"
              trigger={({ toggle, open }) => (
                <button
                  type="button"
                  onClick={toggle}
                  className={cx(
                    "flex size-8 cursor-pointer sm:size-9 items-center justify-center rounded-full bg-lilac text-xs font-bold text-violet ring-2 transition",
                    open ? "ring-edge" : "ring-transparent hover:ring-accent",
                  )}
                  aria-label={`Profile: ${user.username}`}
                  aria-haspopup="menu"
                  aria-expanded={open}
                >
                  {initials(user.username)}
                </button>
              )}
            >
              {(close) => (
                <>
                  <div className="px-3 py-2.5">
                    <div className="truncate text-sm font-semibold text-ink">{user.username}</div>
                    <div className="mt-0.5 flex items-center gap-1 text-xs text-muted capitalize">
                      {isAdmin && <ShieldCheck className="size-3.5 text-green" aria-hidden />}
                      {user.role}
                      {system && <span className="normal-case"> · {system.server_name}</span>}
                    </div>
                  </div>
                  <div className="my-1 border-t border-edge" />
                  <MenuItem
                    icon={Settings}
                    onSelect={() => {
                      close();
                      navigate(routes.settings);
                    }}
                  >
                    Settings
                  </MenuItem>
                  <MenuItem
                    icon={LogOut}
                    onSelect={() => {
                      close();
                      void logout();
                    }}
                  >
                    Sign out
                  </MenuItem>
                </>
              )}
            </Dropdown>
          )}
        </div>
      </div>
    </header>
  );
}
