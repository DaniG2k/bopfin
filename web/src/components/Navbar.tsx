import { Clapperboard, House, LogOut, Monitor, Moon, Music, Search, Settings, ShieldCheck, Sun, Tv, type LucideIcon } from "lucide-react";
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
  return (
    <span className={cx("brand", className)}>
      <img src="/bopfin-logo.png" alt="" className="size-[1.25em]" />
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
