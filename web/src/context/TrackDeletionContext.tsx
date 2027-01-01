import { createContext, useContext, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { Trash2 } from "lucide-react";
import { api, errorMessage } from "../api/client";
import type { Track } from "../api/types";
import { MediaArt } from "../components/MediaArt";
import { QualityBadge } from "../components/QualityBadge";
import { FormError, Spinner, useEscape } from "../components/ui";
import { useScrollLock } from "../lib/hooks";
import { refreshPlaylists, resetPlaylists } from "../lib/playlists";
import { useAudioEngine } from "./AudioPlayerContext";
import { useAuth } from "./AuthContext";
import { useToast } from "./ToastContext";

const TrackDeletionContext = createContext<((track: Track) => void) | null>(null);

export function useTrackDeletion() {
  return useContext(TrackDeletionContext);
}

/** Keep the selected song independent of virtual rows, open menus and the advancing player. */
export function TrackDeletionProvider({ children }: { children: ReactNode }) {
  const { isAdmin } = useAuth();
  const [track, setTrack] = useState<Track | null>(null);
  return (
    <TrackDeletionContext value={isAdmin ? setTrack : null}>
      {children}
      {isAdmin && track && <DeleteTrackModal track={track} onClose={() => setTrack(null)} />}
    </TrackDeletionContext>
  );
}

function DeleteTrackModal({ track, onClose }: { track: Track; onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const { bumpLibrary, refreshSystem } = useAuth();
  const engine = useAudioEngine();
  const notify = useToast();
  const cancel = () => {
    if (!busy) onClose();
  };

  useScrollLock();
  useEscape(cancel);
  // The native modal contains focus, makes the underlying controls inert and
  // restores focus to the menu trigger on close, if it's still on screen.
  useLayoutEffect(() => {
    const node = dialog.current!;
    node.showModal();
    return () => node.close();
  }, []);

  const remove = async () => {
    if (busy) return;
    setBusy(true);
    setError(null);
    try {
      await api.deleteTrack(track.id);
    } catch (cause) {
      setError(errorMessage(cause, "Couldn't delete the song."));
      setBusy(false);
      return;
    }
    void engine.removeTrack(track.id);
    bumpLibrary();
    void refreshSystem();
    resetPlaylists();
    void refreshPlaylists().catch(() => undefined);
    notify(`Deleted “${track.title}”`, "success");
    onClose();
  };

  return (
    <dialog
      ref={dialog}
      aria-labelledby="delete-track-title"
      aria-describedby="delete-track-warning"
      className="animate-pop fixed inset-0 m-auto max-h-[calc(100dvh-1.5rem)] w-[calc(100%-1.5rem)] max-w-md rounded-3xl border border-edge bg-card text-ink shadow-panel backdrop:bg-theater/45"
      onCancel={(event) => {
        event.preventDefault();
        cancel();
      }}
      onPointerDown={(event) => {
        if (event.target === event.currentTarget) cancel();
      }}
      onKeyDown={(event) => {
        if (event.key !== "Escape") event.stopPropagation();
      }}
    >
      <div className="space-y-4 p-5 sm:p-6">
        <h2 id="delete-track-title" className="font-display text-xl">Delete song permanently?</h2>
        <div className="flex items-center gap-3 rounded-2xl border border-edge bg-soft p-3">
          <MediaArt src={track.art_url} title={track.album} variant="album" className="size-16 shrink-0 rounded-xl" />
          <div className="min-w-0 text-sm wrap-anywhere">
            <div className="font-bold">{track.title}</div>
            <div className="mb-1 text-muted">{track.artist} — {track.album}</div>
            <QualityBadge track={track} />
          </div>
        </div>
        <p id="delete-track-warning" className="text-sm leading-relaxed">
          This permanently deletes the audio file from the server’s disk and removes the song from everyone’s library and playlists. This can’t be undone.
        </p>
        <FormError message={error} />
        <div className="flex flex-wrap justify-end gap-2 pt-1">
          <button type="button" className="btn btn-outline cursor-pointer" disabled={busy} onClick={cancel}>
            Cancel
          </button>
          <button type="button" className="btn btn-danger cursor-pointer" disabled={busy} onClick={() => void remove()}>
            {busy ? <Spinner className="size-4" /> : <Trash2 className="size-4" aria-hidden />}
            {busy ? "Deleting…" : "Delete permanently"}
          </button>
        </div>
      </div>
    </dialog>
  );
}
