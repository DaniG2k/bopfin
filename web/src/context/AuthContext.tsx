import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { ApiError, api, onUnauthorized } from "../api/client";
import type { ScanOptions, ScanStatus, SetupRequest, SystemStatus, User } from "../api/types";
import { resetFavoritesCache } from "../lib/favorites";
import { resetPlaylists } from "../lib/playlists";

/**
 * - `loading`  probing the server
 * - `offline`  the server can't be reached
 * - `setup`    first run: no admin account yet
 * - `login`    initialized, but no valid session
 * - `ready`    signed in
 */
export type AuthPhase = "loading" | "offline" | "setup" | "login" | "ready";

const SCAN_POLL_ACTIVE_MS = 1200;
const SCAN_POLL_IDLE_MS = 12000;

interface AuthContextValue {
  phase: AuthPhase;
  system: SystemStatus | null;
  user: User | null;
  isAdmin: boolean;
  /** Live library scan status, polled while signed in. */
  scan: ScanStatus | null;
  /** Bumped whenever library contents changed (a scan finished, a library was removed). */
  libraryRevision: number;
  login: (username: string, password: string) => Promise<void>;
  logout: () => Promise<void>;
  /** Creates the admin account + libraries, signs in and kicks off the first scan. */
  setup: (request: SetupRequest) => Promise<void>;
  retry: () => void;
  refreshSystem: () => Promise<void>;
  /** Applies a change to `system` right away, ahead of the next `refreshSystem`. */
  patchSystem: (patch: Partial<SystemStatus>) => void;
  startScan: (libraryId: string | null, options?: ScanOptions) => Promise<void>;
  bumpLibrary: () => void;
}

const AuthContext = createContext<AuthContextValue | null>(null);

/** Module-level caches hold one user's data; every change of who is signed in starts them empty. */
function resetUserCaches(): void {
  resetFavoritesCache();
  resetPlaylists();
}

export function AuthProvider({ children }: { children: ReactNode }) {
  const [phase, setPhase] = useState<AuthPhase>("loading");
  const [system, setSystem] = useState<SystemStatus | null>(null);
  const [user, setUser] = useState<User | null>(null);
  const [scan, setScan] = useState<ScanStatus | null>(null);
  const [libraryRevision, setLibraryRevision] = useState(0);
  const [bootNonce, setBootNonce] = useState(0);

  const scanningRef = useRef(false);
  const pollNowRef = useRef<() => void>(() => undefined);

  /**
   * Bumped by everything that writes `system`. A status read that was already in flight when
   * something newer was written (an optimistic `patchSystem`, a later refresh) describes the
   * past, and is dropped instead of overwriting it.
   */
  const systemGen = useRef(0);

  const refreshSystem = useCallback(async () => {
    const mine = ++systemGen.current;
    try {
      const status = await api.status();
      if (mine === systemGen.current) setSystem(status);
    } catch {
      // Keep the last known status; the next refresh will catch up.
    }
  }, []);

  const patchSystem = useCallback((patch: Partial<SystemStatus>) => {
    systemGen.current += 1;
    setSystem((previous) => (previous ? { ...previous, ...patch } : previous));
  }, []);

  const bumpLibrary = useCallback(() => setLibraryRevision((revision) => revision + 1), []);

  // Boot: is the server initialized, and do we already hold a session?
  useEffect(() => {
    const controller = new AbortController();
    setPhase("loading");
    (async () => {
      const status = await api.status(controller.signal);
      if (controller.signal.aborted) return;
      systemGen.current += 1;
      setSystem(status);
      if (!status.initialized) {
        setPhase("setup");
        return;
      }
      try {
        const me = await api.me();
        if (controller.signal.aborted) return;
        setUser(me.user);
        setPhase("ready");
      } catch (cause) {
        if (controller.signal.aborted) return;
        if (cause instanceof ApiError && cause.status !== 0 && cause.status < 500) setPhase("login");
        else setPhase("offline");
      }
    })().catch(() => {
      if (!controller.signal.aborted) setPhase("offline");
    });
    return () => controller.abort();
  }, [bootNonce]);

  // A 401 from any authenticated endpoint means the session expired or was revoked.
  useEffect(
    () =>
      onUnauthorized(() => {
        resetUserCaches();
        setUser(null);
        setPhase((current) => (current === "ready" ? "login" : current));
      }),
    [],
  );

  const applyScan = useCallback(
    (next: ScanStatus) => {
      const finished = scanningRef.current && !next.scanning;
      scanningRef.current = next.scanning;
      setScan(next);
      if (finished) {
        bumpLibrary();
        void refreshSystem();
      }
    },
    [bumpLibrary, refreshSystem],
  );

  // Scan polling: fast while a scan runs, slow heartbeat otherwise.
  useEffect(() => {
    if (phase !== "ready") return;
    let generation = 0;
    let timer = 0;
    let stopped = false;

    const tick = async () => {
      const mine = ++generation;
      window.clearTimeout(timer);
      try {
        const status = await api.scanStatus();
        if (stopped || mine !== generation) return;
        applyScan(status);
      } catch {
        if (stopped || mine !== generation) return;
      }
      timer = window.setTimeout(tick, scanningRef.current ? SCAN_POLL_ACTIVE_MS : SCAN_POLL_IDLE_MS);
    };

    pollNowRef.current = () => void tick();
    void tick();
    return () => {
      stopped = true;
      window.clearTimeout(timer);
      pollNowRef.current = () => undefined;
    };
  }, [phase, applyScan]);

  const login = useCallback(
    async (username: string, password: string) => {
      const response = await api.login(username, password);
      resetUserCaches();
      setUser(response.user);
      setPhase("ready");
      void refreshSystem();
    },
    [refreshSystem],
  );

  const logout = useCallback(async () => {
    try {
      await api.logout();
    } catch {
      // Even if the request failed the local session is discarded.
    }
    resetUserCaches();
    scanningRef.current = false;
    setScan(null);
    setUser(null);
    setPhase("login");
  }, []);

  const startScan = useCallback(async (libraryId: string | null, options?: ScanOptions) => {
    await api.startScan(libraryId, options);
    // Show the indicator immediately; the poller replaces this with real numbers.
    scanningRef.current = true;
    setScan((previous) => ({
      library_id: libraryId,
      files_scanned: 0,
      files_added: 0,
      files_updated: 0,
      files_removed: 0,
      current_path: null,
      started_at: new Date().toISOString(),
      finished_at: null,
      last_error: null,
      ...previous,
      scanning: true,
    }));
    pollNowRef.current();
  }, []);

  const setup = useCallback(
    async (request: SetupRequest) => {
      const response = await api.setup(request);
      resetUserCaches();
      setUser(response.user);
      patchSystem({ initialized: true, server_name: request.server_name });
      setPhase("ready");
      if (request.libraries.length > 0) {
        try {
          await startScan(null);
        } catch {
          // The server may already be scanning the new libraries on its own.
          pollNowRef.current();
        }
      }
      void refreshSystem();
    },
    [patchSystem, refreshSystem, startScan],
  );

  const retry = useCallback(() => setBootNonce((nonce) => nonce + 1), []);

  const value = useMemo<AuthContextValue>(
    () => ({
      phase,
      system,
      user,
      isAdmin: user?.role === "admin",
      scan,
      libraryRevision,
      login,
      logout,
      setup,
      retry,
      refreshSystem,
      patchSystem,
      startScan,
      bumpLibrary,
    }),
    [phase, system, user, scan, libraryRevision, login, logout, setup, retry, refreshSystem, patchSystem, startScan, bumpLibrary],
  );

  return <AuthContext value={value}>{children}</AuthContext>;
}

export function useAuth(): AuthContextValue {
  const value = useContext(AuthContext);
  if (!value) throw new Error("useAuth must be used inside <AuthProvider>");
  return value;
}
