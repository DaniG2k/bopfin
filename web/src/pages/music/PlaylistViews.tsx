import { useState, type FormEvent } from "react";
import { ListMusic, ListX, Pencil, Plus, Trash2 } from "lucide-react";
import { api, errorMessage } from "../../api/client";
import type { Playlist } from "../../api/types";
import { formatRelative, formatRuntime, plural } from "../../lib/format";
import { useAsync } from "../../lib/hooks";
import { refreshPlaylists, usePlaylists } from "../../lib/playlists";
import { Link, navigate, routes } from "../../lib/router";
import { useAudioEngine } from "../../context/AudioPlayerContext";
import { useToast } from "../../context/ToastContext";
import { MediaArt } from "../../components/MediaArt";
import { EmptyState, ErrorState, FormError, MenuItem, Modal, ModalHeader, Spinner } from "../../components/ui";
import { ALBUM_GRID, BackLink, DetailHeader, PlayActions, TrackTable } from "./shared";

function playlistFacts(playlist: Playlist): string {
  return [plural(playlist.track_count, "track"), formatRuntime(playlist.duration_sec)].filter(Boolean).join(" · ");
}

/** Create or edit a playlist's name and description. */
function PlaylistFormModal({ playlist, onClose, onSaved }: { playlist?: Playlist; onClose: () => void; onSaved: (playlist: Playlist | null) => void }) {
  const [name, setName] = useState(playlist?.name ?? "");
  const [description, setDescription] = useState(playlist?.description ?? "");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (!name.trim()) return;
    setBusy(true);
    setError(null);
    const body = { name: name.trim(), description: description.trim() || null };
    try {
      const saved = playlist ? ((await api.updatePlaylist(playlist.id, body))?.playlist ?? null) : await api.createPlaylist(body);
      await refreshPlaylists().catch(() => undefined);
      onSaved(saved);
      onClose();
    } catch (cause) {
      setError(errorMessage(cause, "Couldn't save the playlist."));
      setBusy(false);
    }
  };

  return (
    <Modal onClose={onClose} label={playlist ? "Edit playlist" : "New playlist"} className="max-w-md">
      <ModalHeader title={playlist ? "Edit playlist" : "New playlist"} onClose={onClose} />
      <form onSubmit={(event) => void submit(event)} className="space-y-4 p-5">
        <div>
          <label className="field-label" htmlFor="playlist-name">
            Name
          </label>
          <input id="playlist-name" className="field" value={name} onChange={(event) => setName(event.target.value)} placeholder="Late Night Vinyl" autoFocus maxLength={120} />
        </div>
        <div>
          <label className="field-label" htmlFor="playlist-description">
            Description <span className="font-normal text-muted normal-case">(optional)</span>
          </label>
          <textarea
            id="playlist-description"
            className="field min-h-20 resize-y"
            value={description}
            onChange={(event) => setDescription(event.target.value)}
            placeholder="What is this playlist for?"
            maxLength={500}
          />
        </div>
        <FormError message={error} />
        <div className="flex justify-end gap-2 pt-1">
          <button type="button" className="btn btn-outline cursor-pointer" onClick={onClose}>
            Cancel
          </button>
          <button type="submit" className="btn btn-primary cursor-pointer" disabled={busy || !name.trim()}>
            {busy && <Spinner className="size-4" />}
            {playlist ? "Save changes" : "Create playlist"}
          </button>
        </div>
      </form>
    </Modal>
  );
}

export function PlaylistsTab() {
  const playlists = usePlaylists();
  const [creating, setCreating] = useState(false);

  return (
    <section aria-label="Playlists">
      <div className="mb-5 flex items-center justify-between gap-3">
        <span className="text-sm text-muted">{playlists && plural(playlists.length, "playlist")}</span>
        <button type="button" className="btn btn-primary cursor-pointer rounded-full" onClick={() => setCreating(true)}>
          <Plus className="size-4" aria-hidden />
          New playlist
        </button>
      </div>

      {playlists === null ? (
        <div className="flex h-40 items-center justify-center">
          <Spinner className="size-7 text-muted" />
        </div>
      ) : playlists.length === 0 ? (
        <EmptyState
          icon={ListMusic}
          title="No playlists yet"
          message="Create one, then use the ⋯ menu on any track to add it. Playlists can be shuffled as their own deck."
        />
      ) : (
        <div className={ALBUM_GRID}>
          {playlists.map((playlist) => (
            <Link key={playlist.id} to={routes.playlist(playlist.id)} className="group/card block cursor-pointer">
              <MediaArt
                src={null}
                title={playlist.name}
                subtitle={plural(playlist.track_count, "track")}
                variant="album"
                className="aspect-square w-full rounded-2xl shadow-card ring-1 ring-edge transition duration-300 ease-out-expo group-hover/card:-translate-y-1 group-hover/card:shadow-panel group-hover/card:ring-accent"
              />
              <div className="mt-2.5 truncate text-sm font-semibold text-ink">{playlist.name}</div>
              <div className="truncate text-xs text-muted">
                {playlistFacts(playlist)} · updated {formatRelative(playlist.updated_at)}
              </div>
            </Link>
          ))}
        </div>
      )}

      {creating && (
        <PlaylistFormModal
          onClose={() => setCreating(false)}
          onSaved={(playlist) => {
            if (playlist) navigate(routes.playlist(playlist.id));
          }}
        />
      )}
    </section>
  );
}

export function PlaylistDetail({ id }: { id: string }) {
  const engine = useAudioEngine();
  const notify = useToast();
  const { data, error, reload, setData } = useAsync((signal) => api.playlist(id, signal), [id]);
  const [editing, setEditing] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [deleting, setDeleting] = useState(false);

  if (error && !data) return <ErrorState message={error} onRetry={reload} />;
  if (!data) {
    return (
      <div className="flex h-[60vh] items-center justify-center">
        <Spinner className="size-8 text-muted" />
      </div>
    );
  }

  const { playlist, tracks } = data;

  const removeTrack = async (trackId: string, title: string) => {
    try {
      await api.removePlaylistItem(playlist.id, trackId);
      setData((previous) => (previous ? { ...previous, tracks: previous.tracks.filter((track) => track.id !== trackId) } : previous));
      notify(`Removed “${title}”`, "success");
      void refreshPlaylists().catch(() => undefined);
      reload();
    } catch (cause) {
      notify(errorMessage(cause, "Couldn't remove the track."), "error");
    }
  };

  const remove = async () => {
    setDeleting(true);
    try {
      await api.deletePlaylist(playlist.id);
      await refreshPlaylists().catch(() => undefined);
      notify(`Deleted “${playlist.name}”`, "success");
      navigate(routes.playlists, { replace: true });
    } catch (cause) {
      notify(errorMessage(cause, "Couldn't delete the playlist."), "error");
      setDeleting(false);
    }
  };

  return (
    <div className="animate-fade-in pb-16">
      <div className="px-4 pt-6 md:px-12">
        <BackLink to={routes.playlists}>Playlists</BackLink>
      </div>
      <DetailHeader
        art={tracks[0]?.art_url ?? null}
        artTitle={playlist.name}
        artVariant="album"
        eyebrow="Playlist"
        title={playlist.name}
        subtitle={playlist.description}
        facts={[plural(tracks.length, "track"), formatRuntime(playlist.duration_sec), `updated ${formatRelative(playlist.updated_at)}`]}
      >
        <PlayActions tracks={tracks} label={playlist.name} onShuffle={() => void engine.startShuffle({ playlist_id: playlist.id }, playlist.name)} />
        <button type="button" className="icon-btn icon-btn-ring size-12 cursor-pointer" onClick={() => setEditing(true)} aria-label="Edit playlist" title="Edit playlist">
          <Pencil className="size-[18px]" aria-hidden />
        </button>
        <button type="button" className="icon-btn icon-btn-ring size-12 cursor-pointer hover:text-danger" onClick={() => setConfirmDelete(true)} aria-label="Delete playlist" title="Delete playlist">
          <Trash2 className="size-[18px]" aria-hidden />
        </button>
      </DetailHeader>

      <div className="px-1 md:px-9">
        {tracks.length === 0 ? (
          <EmptyState icon={ListMusic} title="This playlist is empty" message="Open the ⋯ menu on any track and choose this playlist to add it." />
        ) : (
          <TrackTable
            tracks={tracks}
            label={playlist.name}
            menuExtra={(track, close) => (
              <MenuItem
                icon={ListX}
                danger
                onSelect={() => {
                  close();
                  void removeTrack(track.id, track.title);
                }}
              >
                Remove from this playlist
              </MenuItem>
            )}
          />
        )}
      </div>

      {editing && <PlaylistFormModal playlist={playlist} onClose={() => setEditing(false)} onSaved={reload} />}

      {confirmDelete && (
        <Modal onClose={() => setConfirmDelete(false)} label="Delete playlist" className="max-w-sm">
          <div className="p-6">
            <h2 className="font-display text-lg text-ink">Delete “{playlist.name}”?</h2>
            <p className="mt-2 text-sm leading-relaxed text-muted">The playlist is removed for good. The tracks themselves stay in your library.</p>
            <div className="mt-6 flex justify-end gap-2">
              <button type="button" className="btn btn-outline cursor-pointer" onClick={() => setConfirmDelete(false)}>
                Cancel
              </button>
              <button type="button" className="btn btn-primary cursor-pointer" disabled={deleting} onClick={() => void remove()}>
                {deleting && <Spinner className="size-4" />}
                Delete playlist
              </button>
            </div>
          </div>
        </Modal>
      )}
    </div>
  );
}
