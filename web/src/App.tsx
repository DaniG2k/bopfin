import { useEffect, useState } from "react";
import { Compass, ServerCrash } from "lucide-react";
import { isTypingTarget, useKeydown } from "./lib/hooks";
import { Link, routes, useRoute, type Route } from "./lib/router";
import { AudioPlayerProvider, useAudioSelector } from "./context/AudioPlayerContext";
import { AuthProvider, useAuth } from "./context/AuthContext";
import { TrackDeletionProvider } from "./context/TrackDeletionContext";
import { ToastProvider } from "./context/ToastContext";
import { VideoPlayerProvider, useVideoPlayer } from "./context/VideoPlayerContext";
import { AudioPlayerBar } from "./components/AudioPlayerBar";
import { AuthBackdrop } from "./components/AuthBackdrop";
import { BackdropLayer } from "./components/BackdropLayer";
import { CinemaVideoPlayerHost } from "./components/CinemaVideoPlayer";
import { CommandSearch } from "./components/CommandSearch";
import { MediaDetailModal } from "./components/MediaDetailModal";
import { Navbar, BopfinLogo } from "./components/Navbar";
import { QueueDrawer } from "./components/QueueDrawer";
import { EmptyState, Spinner, cx } from "./components/ui";
import { HomePage } from "./pages/HomePage";
import { LoginPage } from "./pages/LoginPage";
import { MoviesPage } from "./pages/MoviesPage";
import { MusicPage } from "./pages/MusicPage";
import { SettingsPage } from "./pages/SettingsPage";
import { SetupPage } from "./pages/SetupPage";
import { ShowsPage } from "./pages/ShowsPage";

const PAGE_TITLES: Record<string, string> = {
  movies: "Movies",
  shows: "TV Shows",
  music: "Music",
  settings: "Settings",
};

function Page({ route }: { route: Route }) {
  switch (route.segments[0]) {
    case undefined:
      return <HomePage />;
    case "movies":
      return <MoviesPage />;
    case "shows":
      return <ShowsPage />;
    case "music":
      return <MusicPage />;
    case "settings":
      return <SettingsPage />;
    default:
      return (
        <EmptyState
          icon={Compass}
          title="This page doesn't exist"
          message="The link may be out of date."
          action={
            <Link to={routes.home} className="btn btn-primary cursor-pointer">
              Back to Home
            </Link>
          }
        />
      );
  }
}

/** Everything a signed-in user sees. Players live here, above the routed page, so they persist across navigation. */
function Shell() {
  const route = useRoute();
  const { system } = useAuth();
  const { session } = useVideoPlayer();
  const [searching, setSearching] = useState(false);
  const playerVisible = useAudioSelector((state) => state.index >= 0 || state.starting);
  const nowPlaying = useAudioSelector((state) => (state.playing ? (state.queue[state.index]?.track ?? null) : null));
  const watching = session !== null;

  useKeydown((event) => {
    if (watching || event.defaultPrevented) return;
    const commandK = (event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "k";
    const slash = event.key === "/" && !event.metaKey && !event.ctrlKey && !event.altKey && !isTypingTarget(event.target);
    if (!commandK && !slash) return;
    event.preventDefault();
    setSearching((open) => (commandK ? !open : true));
  });

  useEffect(() => {
    const server = system?.server_name ?? "Bopfin";
    const section = PAGE_TITLES[route.segments[0] ?? ""];
    document.title = nowPlaying ? `${nowPlaying.title} · ${nowPlaying.artist}` : section ? `${section} · ${server}` : server;
  }, [route.segments, system?.server_name, nowPlaying]);

  return (
    <>
      <Navbar onSearch={() => setSearching(true)} />
      <main className={cx("min-h-dvh pt-16", playerVisible && "pb-[var(--player-clearance)]")}>
        <Page route={route} />
      </main>
      <MediaDetailModal />
      {searching && !watching && <CommandSearch onClose={() => setSearching(false)} />}
      <QueueDrawer />
      <AudioPlayerBar />
      <CinemaVideoPlayerHost />
    </>
  );
}

function Splash() {
  return (
    <div className="flex min-h-dvh flex-col items-center justify-center gap-6 bg-paper">
      <BopfinLogo className="animate-fade-in text-3xl" />
      <Spinner className="size-6 text-violet" />
    </div>
  );
}

function Offline({ onRetry }: { onRetry: () => void }) {
  return (
    <AuthBackdrop>
      <div className="bg-card rounded-3xl border border-edge p-8 text-center shadow-panel">
        <ServerCrash className="mx-auto size-10 text-danger" aria-hidden />
        <h1 className="mt-4 font-display text-2xl text-ink">Can't reach the server</h1>
        <p className="mt-2 text-sm leading-relaxed text-muted">Bopfin isn't responding. Check that the server is running and that this device is on the same network.</p>
        <button type="button" className="btn btn-lg btn-primary mt-6 cursor-pointer" onClick={onRetry}>
          Try again
        </button>
      </div>
    </AuthBackdrop>
  );
}

function Gate() {
  const { phase, retry } = useAuth();
  switch (phase) {
    case "loading":
      return <Splash />;
    case "offline":
      return <Offline onRetry={retry} />;
    case "setup":
      return <SetupPage />;
    case "login":
      return <LoginPage />;
    case "ready":
      return (
        <AudioPlayerProvider>
          <VideoPlayerProvider>
            <TrackDeletionProvider>
              <Shell />
            </TrackDeletionProvider>
          </VideoPlayerProvider>
        </AudioPlayerProvider>
      );
  }
}

export function App() {
  return (
    <ToastProvider>
      <AuthProvider>
        <BackdropLayer />
        <Gate />
      </AuthProvider>
    </ToastProvider>
  );
}
