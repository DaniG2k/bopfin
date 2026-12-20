import { useEffect, useState, type FormEvent, type ReactNode } from "react";
import {
  CircleCheck,
  Cpu,
  Database,
  FolderPlus,
  KeyRound,
  LogOut,
  RefreshCw,
  Server,
  ShieldCheck,
  SlidersHorizontal,
  Trash2,
  TriangleAlert,
  UserPlus,
  Users,
  type LucideIcon,
} from "lucide-react";
import { AUDIO_QUALITIES, api, errorMessage } from "../api/client";
import type { HwAccel, Library, LibraryInput, ScanStatus, Settings, SettingsPatch, ShuffleMode, User, UserRole } from "../api/types";
import { formatCount, formatDate, formatRelative, plural } from "../lib/format";
import { useAsync } from "../lib/hooks";
import { useAudioEngine, useAudioPlayer } from "../context/AudioPlayerContext";
import { useAuth } from "../context/AuthContext";
import { useToast } from "../context/ToastContext";
import { LibraryFields, libraryKindMeta } from "../components/LibraryFields";
import { ErrorState, FormError, Modal, Pill, Segmented, Spinner, cx } from "../components/ui";

const HW_ACCELS: { id: HwAccel; label: string; hint: string }[] = [
  { id: "auto", label: "Automatic", hint: "Use the best encoder Bopfin detects on this machine" },
  { id: "vaapi", label: "VAAPI", hint: "Intel / AMD GPUs on Linux" },
  { id: "qsv", label: "Quick Sync", hint: "Intel integrated graphics" },
  { id: "nvenc", label: "NVENC", hint: "NVIDIA GPUs" },
  { id: "videotoolbox", label: "VideoToolbox", hint: "Apple Silicon and Intel Macs" },
  { id: "none", label: "Software", hint: "CPU only (libx264): works everywhere, slowest" },
];

const SHUFFLE_OPTIONS: { id: ShuffleMode; label: string }[] = [
  { id: "smart", label: "Smart Shuffle" },
  { id: "uniform", label: "Pure Random" },
];

function Section({ icon: Icon, title, description, children, action }: { icon: LucideIcon; title: string; description: string; children: ReactNode; action?: ReactNode }) {
  return (
    <section className="rounded-3xl border border-edge bg-card shadow-card p-4 sm:p-5 md:p-7">
      <div className="mb-5 flex flex-wrap items-start justify-between gap-3">
        <div className="flex items-start gap-3.5">
          <span className="flex size-10 shrink-0 items-center justify-center rounded-xl bg-lilac text-violet">
            <Icon className="size-5" aria-hidden />
          </span>
          <div>
            <h2 className="font-display text-lg text-ink">{title}</h2>
            <p className="mt-0.5 text-sm text-muted">{description}</p>
          </div>
        </div>
        {action}
      </div>
      {children}
    </section>
  );
}

function ConfirmModal({ title, message, confirmLabel, onConfirm, onClose }: { title: string; message: string; confirmLabel: string; onConfirm: () => Promise<void>; onClose: () => void }) {
  const [busy, setBusy] = useState(false);
  return (
    <Modal onClose={onClose} label={title} className="max-w-sm">
      <div className="p-6">
        <h2 className="font-display text-lg text-ink">{title}</h2>
        <p className="mt-2 text-sm leading-relaxed text-muted">{message}</p>
        <div className="mt-6 flex justify-end gap-2">
          <button type="button" className="btn btn-outline cursor-pointer" onClick={onClose}>
            Cancel
          </button>
          <button
            type="button"
            className="btn btn-primary cursor-pointer"
            disabled={busy}
            onClick={() => {
              setBusy(true);
              void onConfirm().finally(onClose);
            }}
          >
            {busy && <Spinner className="size-4" />}
            {confirmLabel}
          </button>
        </div>
      </div>
    </Modal>
  );
}

// ── Libraries & scanning ─────────────────────────────────────────────────────

function ScanPanel({ scan }: { scan: ScanStatus | null }) {
  if (!scan) return null;
  const counters: [string, number][] = [
    ["Scanned", scan.files_scanned],
    ["Added", scan.files_added],
    ["Updated", scan.files_updated],
    ["Removed", scan.files_removed],
  ];
  if (!scan.scanning && !scan.finished_at && !scan.last_error) return null;

  return (
    <div className={cx("mb-5 rounded-xl border p-4", scan.scanning ? "border-green/30 bg-mint" : "border-edge bg-soft")} aria-live="polite">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-2 text-sm font-semibold text-ink">
          {scan.scanning ? <Spinner className="size-4 text-green" /> : <CircleCheck className="size-4 text-green" aria-hidden />}
          {scan.scanning ? "Scanning library…" : `Last scan finished ${formatRelative(scan.finished_at)}`}
        </div>
        <dl className="flex gap-5">
          {counters.map(([label, value]) => (
            <div key={label} className="text-right">
              <dd className="font-mono text-sm font-semibold text-ink tabular-nums">{formatCount(value)}</dd>
              <dt className="text-[10px] font-semibold tracking-wider text-muted uppercase">{label}</dt>
            </div>
          ))}
        </dl>
      </div>
      {scan.scanning && (
        <>
          {/* The total isn't known until the walk completes, so the bar is indeterminate. */}
          <div className="mt-3 h-1.5 overflow-hidden rounded-full bg-soft" role="progressbar" aria-label="Library scan in progress">
            <div className="animate-indeterminate h-full w-1/3 rounded-full progress-fill" />
          </div>
          <p className="mt-2 truncate font-mono text-xs text-muted" title={scan.current_path ?? undefined}>
            {scan.current_path ?? "Walking folders…"}
          </p>
        </>
      )}
      {scan.last_error && (
        <p className="mt-3 flex items-start gap-2 text-sm text-danger">
          <TriangleAlert className="mt-0.5 size-4 shrink-0 text-danger" aria-hidden />
          {scan.last_error}
        </p>
      )}
    </div>
  );
}

function LibrariesSection() {
  const notify = useToast();
  const { isAdmin, scan, libraryRevision, startScan, bumpLibrary, refreshSystem } = useAuth();
  const libraries = useAsync(() => api.libraries(), [libraryRevision]);
  const [adding, setAdding] = useState(false);
  const [draft, setDraft] = useState<LibraryInput>({ name: "Movies", kind: "movies", path: "" });
  const [saving, setSaving] = useState(false);
  const [formError, setFormError] = useState<string | null>(null);
  const [removing, setRemoving] = useState<Library | null>(null);
  const scanning = scan?.scanning === true;

  const runScan = async (libraryId: string | null) => {
    try {
      await startScan(libraryId);
    } catch (cause) {
      notify(errorMessage(cause, "Couldn't start the scan."), "error");
    }
  };

  const add = async (event: FormEvent) => {
    event.preventDefault();
    const input = { ...draft, name: draft.name.trim() || libraryKindMeta(draft.kind).defaultName, path: draft.path.trim() };
    if (!input.path) {
      setFormError("Choose the folder this library should scan.");
      return;
    }
    setSaving(true);
    setFormError(null);
    try {
      const library = await api.createLibrary(input);
      notify(`Added “${library.name}” — scanning now`, "success");
      setAdding(false);
      setDraft({ name: "Movies", kind: "movies", path: "" });
      libraries.reload();
      void refreshSystem();
      await runScan(library.id);
    } catch (cause) {
      setFormError(errorMessage(cause, "Couldn't add the library."));
    } finally {
      setSaving(false);
    }
  };

  const remove = async (library: Library) => {
    try {
      await api.deleteLibrary(library.id);
      notify(`Removed “${library.name}”`, "success");
      bumpLibrary();
      void refreshSystem();
    } catch (cause) {
      notify(errorMessage(cause, "Couldn't remove the library."), "error");
    }
  };

  return (
    <Section
      icon={Database}
      title="Libraries"
      description="Folders Bopfin scans for movies, shows and music."
      action={
        isAdmin && (
          <div className="flex gap-2">
            <button type="button" className="btn btn-outline cursor-pointer" disabled={scanning} onClick={() => void runScan(null)}>
              <RefreshCw className={cx("size-4", scanning && "animate-spin")} aria-hidden />
              {scanning ? "Scanning…" : "Scan all"}
            </button>
            <button type="button" className="btn btn-primary cursor-pointer" onClick={() => setAdding((open) => !open)}>
              <FolderPlus className="size-4" aria-hidden />
              Add library
            </button>
          </div>
        )
      }
    >
      <ScanPanel scan={scan} />

      {adding && (
        <form onSubmit={(event) => void add(event)} className="animate-rise mb-5 space-y-4 rounded-xl border border-edge bg-soft p-4">
          <LibraryFields value={draft} onChange={setDraft} idPrefix="new-library" />
          <FormError message={formError} />
          <div className="flex justify-end gap-2">
            <button type="button" className="btn btn-outline cursor-pointer" onClick={() => setAdding(false)}>
              Cancel
            </button>
            <button type="submit" className="btn btn-primary cursor-pointer" disabled={saving}>
              {saving && <Spinner className="size-4" />}
              Add &amp; scan
            </button>
          </div>
        </form>
      )}

      {libraries.error && !libraries.data ? (
        <ErrorState message={libraries.error} onRetry={libraries.reload} />
      ) : !libraries.data ? (
        <div className="skeleton h-20 rounded-xl" />
      ) : libraries.data.length === 0 ? (
        <p className="rounded-xl border border-dashed border-edge px-4 py-8 text-center text-sm text-muted">
          No libraries yet. {isAdmin ? "Add one to start building your collection." : "Ask an admin to add one."}
        </p>
      ) : (
        <ul className="divide-y divide-edge overflow-hidden rounded-xl border border-edge">
          {libraries.data.map((library) => {
            const meta = libraryKindMeta(library.kind);
            const active = scanning && (scan?.library_id === null || scan?.library_id === library.id);
            return (
              <li key={library.id} className="flex flex-wrap items-center gap-4 bg-soft px-4 py-3.5">
                <span className="flex size-10 shrink-0 items-center justify-center rounded-lg bg-lilac text-violet">
                  <meta.icon className="size-5" aria-hidden />
                </span>
                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-2">
                    <span className="truncate font-semibold text-ink">{library.name}</span>
                    <Pill>{meta.label}</Pill>
                    {active && <Pill tone="lossless">Scanning</Pill>}
                  </div>
                  <div className="truncate font-mono text-xs text-muted" title={library.path}>
                    {library.path}
                  </div>
                </div>
                <div className="text-right text-xs text-muted">
                  <div className="font-semibold text-ink tabular-nums">{plural(library.item_count, "item")}</div>
                  <div>Scanned {formatRelative(library.last_scan_at)}</div>
                </div>
                {isAdmin && (
                  <div className="flex gap-1">
                    <button type="button" className="icon-btn cursor-pointer" disabled={scanning} onClick={() => void runScan(library.id)} aria-label={`Scan ${library.name}`} title="Scan this library">
                      <RefreshCw className={cx("size-4", active && "animate-spin")} aria-hidden />
                    </button>
                    <button type="button" className="icon-btn cursor-pointer hover:text-danger" onClick={() => setRemoving(library)} aria-label={`Remove ${library.name}`} title="Remove this library">
                      <Trash2 className="size-4" aria-hidden />
                    </button>
                  </div>
                )}
              </li>
            );
          })}
        </ul>
      )}

      {removing && (
        <ConfirmModal
          title={`Remove “${removing.name}”?`}
          message="Its titles, watch progress and play counts leave Bopfin. The files on disk are never touched."
          confirmLabel="Remove library"
          onConfirm={() => remove(removing)}
          onClose={() => setRemoving(null)}
        />
      )}
    </Section>
  );
}

// ── Admin: server settings ───────────────────────────────────────────────────

type SaveSettings = (patch: SettingsPatch, message: string) => Promise<boolean>;

function TranscodingSection({ settings, save }: { settings: Settings; save: SaveSettings }) {
  const { system } = useAuth();
  const [jobs, setJobs] = useState(settings.max_transcode_jobs);
  useEffect(() => setJobs(settings.max_transcode_jobs), [settings.max_transcode_jobs]);

  const changeJobs = (next: number) => {
    const value = Math.min(16, Math.max(1, next));
    setJobs(value);
    void save({ max_transcode_jobs: value }, `Up to ${value} simultaneous transcode${value === 1 ? "" : "s"}`);
  };

  return (
    <Section icon={Cpu} title="Transcoding" description="How .avi, .ogm, HEVC and other non-browser formats are converted to HLS on the fly.">
      <div className="mb-5 flex flex-wrap gap-2">
        <Pill tone={system?.ffmpeg_available ? "lossless" : "crimson"}>{system?.ffmpeg_available ? "FFmpeg ready" : "FFmpeg missing"}</Pill>
        {system && <Pill>Detected: {system.hw_accel || "none"}</Pill>}
      </div>
      {system && !system.ffmpeg_available && (
        <div className="mb-5">
          <FormError message="FFmpeg wasn't found on the server. Direct Play still works, but files that need transcoding can't be played until it is installed." />
        </div>
      )}

      <span className="field-label">Hardware acceleration</span>
      <div className="grid gap-2 sm:grid-cols-2 lg:grid-cols-3" role="radiogroup" aria-label="Hardware acceleration">
        {HW_ACCELS.map((option) => {
          const selected = settings.transcode_hw_accel === option.id;
          return (
            <button
              key={option.id}
              type="button"
              role="radio"
              aria-checked={selected}
              onClick={() => !selected && void save({ transcode_hw_accel: option.id }, `Hardware acceleration: ${option.label}`)}
              className={cx(
                "cursor-pointer rounded-xl border p-3.5 text-left transition",
                selected ? "border-accent bg-lilac" : "border-edge bg-soft hover:border-accent",
              )}
            >
              <div className="flex items-center justify-between gap-2 text-sm font-semibold text-ink">
                {option.label}
                {selected && <CircleCheck className="size-4 text-violet" aria-hidden />}
              </div>
              <div className="mt-1 text-xs leading-snug text-muted">{option.hint}</div>
            </button>
          );
        })}
      </div>

      <div className="mt-6 flex flex-wrap items-center justify-between gap-4">
        <div>
          <div className="text-sm font-semibold text-ink">Simultaneous transcodes</div>
          <div className="text-xs text-muted">Extra viewers wait or fall back to Direct Play once this many sessions are running.</div>
        </div>
        <div className="flex items-center gap-1 rounded-full border border-edge bg-soft p-1">
          <button type="button" className="icon-btn size-8 cursor-pointer" onClick={() => changeJobs(jobs - 1)} disabled={jobs <= 1} aria-label="Fewer simultaneous transcodes">
            −
          </button>
          <span className="w-8 text-center font-mono text-sm font-semibold tabular-nums" aria-live="polite">
            {jobs}
          </span>
          <button type="button" className="icon-btn size-8 cursor-pointer" onClick={() => changeJobs(jobs + 1)} disabled={jobs >= 16} aria-label="More simultaneous transcodes">
            +
          </button>
        </div>
      </div>
    </Section>
  );
}

function MetadataSection({ settings, save }: { settings: Settings; save: SaveSettings }) {
  const [key, setKey] = useState("");
  const [busy, setBusy] = useState(false);

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (!key.trim()) return;
    setBusy(true);
    if (await save({ tmdb_api_key: key.trim() }, "TMDB API key saved")) setKey("");
    setBusy(false);
  };

  return (
    <Section icon={KeyRound} title="Metadata" description="A TMDB API key unlocks posters, backdrops, synopses, ratings and genres.">
      <div className="mb-4">
        <Pill tone={settings.tmdb_api_key_set ? "lossless" : "hires"}>{settings.tmdb_api_key_set ? "TMDB key configured" : "No TMDB key — using built-in artwork"}</Pill>
      </div>
      <form onSubmit={(event) => void submit(event)} className="flex flex-wrap gap-2">
        <input
          type="password"
          className="field min-w-0 flex-1 font-mono"
          value={key}
          onChange={(event) => setKey(event.target.value)}
          placeholder={settings.tmdb_api_key_set ? "Enter a new key to replace the current one" : "TMDB API key (v3 auth)"}
          aria-label="TMDB API key"
          autoComplete="off"
        />
        <button type="submit" className="btn btn-primary cursor-pointer" disabled={busy || !key.trim()}>
          {busy && <Spinner className="size-4" />}
          Save key
        </button>
      </form>
      <p className="mt-2 text-xs text-muted">The key is stored on the server and never sent back to the browser. Run a scan afterwards to fetch artwork.</p>
    </Section>
  );
}

function ServerSection({ settings, save }: { settings: Settings; save: SaveSettings }) {
  const { system } = useAuth();
  const [name, setName] = useState(settings.server_name);
  const [busy, setBusy] = useState(false);
  useEffect(() => setName(settings.server_name), [settings.server_name]);
  const dirty = name.trim() !== "" && name.trim() !== settings.server_name;

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (!dirty) return;
    setBusy(true);
    await save({ server_name: name.trim() }, "Server renamed");
    setBusy(false);
  };

  const counts = system?.counts;
  return (
    <Section icon={Server} title="Server" description={system ? `Bopfin ${system.version}` : "Bopfin"}>
      <form onSubmit={(event) => void submit(event)} className="flex flex-wrap items-end gap-2">
        <div className="min-w-0 flex-1">
          <label className="field-label" htmlFor="server-name">
            Server name
          </label>
          <input id="server-name" className="field" value={name} onChange={(event) => setName(event.target.value)} maxLength={60} />
        </div>
        <button type="submit" className="btn btn-primary cursor-pointer" disabled={busy || !dirty}>
          {busy && <Spinner className="size-4" />}
          Rename
        </button>
      </form>
      {counts && (
        <dl className="mt-6 grid grid-cols-3 gap-3 sm:grid-cols-6">
          {(
            [
              ["Movies", counts.movies],
              ["Shows", counts.shows],
              ["Episodes", counts.episodes],
              ["Tracks", counts.tracks],
              ["Albums", counts.albums],
              ["Artists", counts.artists],
            ] as const
          ).map(([label, value]) => (
            <div key={label} className="rounded-xl border border-edge bg-soft px-3 py-2.5">
              <dd className="font-display text-lg text-ink tabular-nums">{formatCount(value)}</dd>
              <dt className="text-[10px] font-semibold tracking-wider text-muted uppercase">{label}</dt>
            </div>
          ))}
        </dl>
      )}
    </Section>
  );
}

function UsersSection() {
  const notify = useToast();
  const { user: me } = useAuth();
  const users = useAsync(() => api.users(), []);
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [role, setRole] = useState<UserRole>("member");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [removing, setRemoving] = useState<User | null>(null);

  const add = async (event: FormEvent) => {
    event.preventDefault();
    if (password.length < 8) {
      setError("Passwords need at least 8 characters.");
      return;
    }
    setBusy(true);
    setError(null);
    try {
      await api.createUser({ username: username.trim(), password, role });
      notify(`Created ${username.trim()}`, "success");
      setUsername("");
      setPassword("");
      setRole("member");
      users.reload();
    } catch (cause) {
      setError(errorMessage(cause, "Couldn't create the user."));
    } finally {
      setBusy(false);
    }
  };

  const remove = async (target: User) => {
    try {
      await api.deleteUser(target.id);
      notify(`Removed ${target.username}`, "success");
      users.reload();
    } catch (cause) {
      notify(errorMessage(cause, "Couldn't remove the user."), "error");
    }
  };

  return (
    <Section icon={Users} title="Users" description="Everyone who can sign in. Members can watch and listen; admins can also manage the server.">
      {users.error && !users.data ? (
        <ErrorState message={users.error} onRetry={users.reload} />
      ) : !users.data ? (
        <div className="skeleton h-16 rounded-xl" />
      ) : (
        <ul className="divide-y divide-edge overflow-hidden rounded-xl border border-edge">
          {users.data.map((entry) => (
            <li key={entry.id} className="flex items-center gap-3 bg-soft px-4 py-3">
              <span className="flex size-9 shrink-0 items-center justify-center rounded-full bg-lilac text-xs font-bold text-violet uppercase">
                {entry.username.slice(0, 2)}
              </span>
              <div className="min-w-0 flex-1">
                <div className="flex items-center gap-2">
                  <span className="truncate font-semibold text-ink">{entry.username}</span>
                  {entry.id === me?.id && <Pill>You</Pill>}
                </div>
                <div className="text-xs text-muted">Joined {formatDate(entry.created_at)}</div>
              </div>
              <Pill tone={entry.role === "admin" ? "lossless" : "neutral"}>{entry.role}</Pill>
              <button
                type="button"
                className="icon-btn cursor-pointer hover:text-danger"
                disabled={entry.id === me?.id}
                onClick={() => setRemoving(entry)}
                aria-label={`Remove ${entry.username}`}
                title={entry.id === me?.id ? "You can't remove your own account" : "Remove user"}
              >
                <Trash2 className="size-4" aria-hidden />
              </button>
            </li>
          ))}
        </ul>
      )}

      <form onSubmit={(event) => void add(event)} className="mt-5 grid gap-3 rounded-xl border border-edge bg-soft p-4 sm:grid-cols-[1fr_1fr_auto_auto] sm:items-end">
        <div>
          <label className="field-label" htmlFor="new-user-name">
            Username
          </label>
          <input id="new-user-name" className="field" value={username} onChange={(event) => setUsername(event.target.value)} autoComplete="off" />
        </div>
        <div>
          <label className="field-label" htmlFor="new-user-password">
            Password
          </label>
          <input id="new-user-password" type="password" className="field" value={password} onChange={(event) => setPassword(event.target.value)} autoComplete="new-password" />
        </div>
        <div>
          <label className="field-label" htmlFor="new-user-role">
            Role
          </label>
          <select id="new-user-role" className="field cursor-pointer" value={role} onChange={(event) => setRole(event.target.value as UserRole)}>
            <option value="member">Member</option>
            <option value="admin">Admin</option>
          </select>
        </div>
        <button type="submit" className="btn btn-primary cursor-pointer py-2.5" disabled={busy || !username.trim() || !password}>
          {busy ? <Spinner className="size-4" /> : <UserPlus className="size-4" aria-hidden />}
          Add user
        </button>
        {error && (
          <div className="sm:col-span-4">
            <FormError message={error} />
          </div>
        )}
      </form>

      {removing && (
        <ConfirmModal
          title={`Remove ${removing.username}?`}
          message="They are signed out everywhere and their watch history and favorites are deleted."
          confirmLabel="Remove user"
          onConfirm={() => remove(removing)}
          onClose={() => setRemoving(null)}
        />
      )}
    </Section>
  );
}

// ── Everyone: playback preferences & account ─────────────────────────────────

function PlaybackSection() {
  const engine = useAudioEngine();
  const { quality, shuffleMode } = useAudioPlayer();
  return (
    <Section icon={SlidersHorizontal} title="Playback" description="Preferences for this browser.">
      <div className="space-y-6">
        <div>
          <span className="field-label">Music streaming quality</span>
          <div className="grid gap-2 sm:grid-cols-2" role="radiogroup" aria-label="Music streaming quality">
            {AUDIO_QUALITIES.map((option) => {
              const selected = option.id === quality;
              return (
                <button
                  key={option.id}
                  type="button"
                  role="radio"
                  aria-checked={selected}
                  onClick={() => engine.setQuality(option.id)}
                  className={cx(
                    "cursor-pointer rounded-xl border p-3.5 text-left transition",
                    selected ? "border-green/60 bg-mint" : "border-edge bg-soft hover:border-accent",
                  )}
                >
                  <div className="flex items-center justify-between gap-2 text-sm font-semibold text-ink">
                    {option.label}
                    {selected && <CircleCheck className="size-4 text-green" aria-hidden />}
                  </div>
                  <div className="mt-1 text-xs text-muted">{option.hint}</div>
                </button>
              );
            })}
          </div>
        </div>
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <div className="text-sm font-semibold text-ink">Default shuffle</div>
            <div className="text-xs text-muted">Smart spaces artists apart across the deck. Pure Random is a uniform Fisher–Yates shuffle.</div>
          </div>
          <Segmented value={shuffleMode} options={SHUFFLE_OPTIONS} onChange={engine.setShuffleMode} label="Default shuffle algorithm" />
        </div>
      </div>
    </Section>
  );
}

function AccountSection() {
  const { user, isAdmin, logout } = useAuth();
  if (!user) return null;
  return (
    <Section
      icon={ShieldCheck}
      title="Account"
      description={`Signed in as ${user.username} (${isAdmin ? "admin" : "member"}).`}
      action={
        <button type="button" className="btn btn-danger cursor-pointer" onClick={() => void logout()}>
          <LogOut className="size-4" aria-hidden />
          Sign out
        </button>
      }
    >
      <p className="text-sm text-muted">Member since {formatDate(user.created_at)}. Signing out stops music playback on this device.</p>
    </Section>
  );
}

function AdminSettings() {
  const notify = useToast();
  const { refreshSystem } = useAuth();
  const { data, error, reload, setData } = useAsync(() => api.settings(), []);

  const save: SaveSettings = async (patch, message) => {
    try {
      const updated = await api.updateSettings(patch);
      // Servers may answer 204; fold the patch into what we already have in that case.
      setData((previous) => {
        if (updated) return updated;
        if (!previous) return previous;
        const { tmdb_api_key: tmdbKey, ...rest } = patch;
        return { ...previous, ...rest, tmdb_api_key_set: previous.tmdb_api_key_set || Boolean(tmdbKey) };
      });
      notify(message, "success");
      void refreshSystem();
      return true;
    } catch (cause) {
      notify(errorMessage(cause, "Couldn't save that setting."), "error");
      return false;
    }
  };

  if (error && !data) return <ErrorState message={error} onRetry={reload} />;
  if (!data) return <div className="skeleton h-64 rounded-2xl" />;
  return (
    <>
      <TranscodingSection settings={data} save={save} />
      <MetadataSection settings={data} save={save} />
      <ServerSection settings={data} save={save} />
      <UsersSection />
    </>
  );
}

export function SettingsPage() {
  const { isAdmin, system } = useAuth();
  const [section, setSection] = useState("all");
  const sections = [
    { id: "all", label: "All" },
    { id: "libraries", label: "Libraries" },
    ...(isAdmin ? [{ id: "server", label: "Server" }] : []),
    { id: "playback", label: "Playback" },
    { id: "account", label: "Account" },
  ];
  const hidden = (id: string) => section !== "all" && section !== id;

  return (
    <div className="animate-fade-in mx-auto max-w-5xl px-4 pt-8 pb-16 md:px-8">
      <h1 className="font-display text-3xl text-ink md:text-4xl">Settings</h1>
      <p className="mt-1 text-sm text-muted">
        {system?.server_name ?? "Bopfin"}
        {system && ` · version ${system.version}`}
      </p>
      <div className="mt-6">
        <Segmented value={section} options={sections} onChange={setSection} label="Settings sections" />
      </div>
      {/* Keep forms mounted so changing sections preserves unsaved edits. */}
      <div className="mt-6 grid grid-cols-1 gap-6">
        <div hidden={hidden("libraries")}><LibrariesSection /></div>
        {isAdmin && <div hidden={hidden("server")} className="space-y-6"><AdminSettings /></div>}
        <div hidden={hidden("playback")}><PlaybackSection /></div>
        <div hidden={hidden("account")}><AccountSection /></div>
      </div>
    </div>
  );
}
