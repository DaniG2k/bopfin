import { useEffect, useRef, useState, type DragEvent, type FormEvent, type ReactNode } from "react";
import {
  Check,
  CircleCheck,
  Cpu,
  Database,
  ExternalLink,
  FolderPlus,
  Heart,
  ImageUp,
  Images,
  KeyRound,
  LogOut,
  Palette,
  RefreshCw,
  Server,
  ShieldCheck,
  SlidersHorizontal,
  Sparkles,
  Trash2,
  TriangleAlert,
  UserPlus,
  Users,
  type LucideIcon,
} from "lucide-react";
import { AUDIO_QUALITIES, api, errorMessage } from "../api/client";
import type { BackgroundPreset, HwAccel, Library, LibraryInput, ScanOptions, ScanStatus, Settings, SettingsPatch, ShuffleMode, SupporterTier, User, UserRole } from "../api/types";
import { formatBytes, formatCount, formatDate, formatDay, formatRelative, plural } from "../lib/format";
import { useAsync, type AsyncState } from "../lib/hooks";
import { useAudioEngine, useAudioPlayer } from "../context/AudioPlayerContext";
import { useAuth } from "../context/AuthContext";
import { useTheme, type Theme } from "../context/ThemeContext";
import { useToast } from "../context/ToastContext";
import { THEMES, type ThemePaletteId } from "../themes";
import { BACKDROP_SCENES, SCENE_FIT, sceneSrc } from "../components/BackdropLayer";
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

  const runScan = async (libraryId: string | null, options?: ScanOptions) => {
    try {
      await startScan(libraryId, options);
      if (options?.refresh_metadata) notify("Refreshing posters & metadata for every library", "success");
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
          <div className="flex flex-wrap gap-2">
            <button type="button" className="btn btn-outline cursor-pointer" disabled={scanning} onClick={() => void runScan(null)}>
              <RefreshCw className={cx("size-4", scanning && "animate-spin")} aria-hidden />
              {scanning ? "Scanning…" : "Scan all"}
            </button>
            <button
              type="button"
              className="btn btn-outline cursor-pointer"
              disabled={scanning}
              onClick={() => void runScan(null, { refresh_metadata: true })}
              title="Look up posters, backdrops, descriptions and episode stills again for every library"
            >
              <Images className="size-4" aria-hidden />
              Refresh posters &amp; metadata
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

// ── Appearance: the server-wide background ───────────────────────────────────

const BACKDROP_TYPES = ["image/jpeg", "image/png", "image/webp"];
const BACKDROP_EXTENSIONS = [".jpg", ".jpeg", ".png", ".webp"];
const BACKDROP_MAX_BYTES = 8 * 1024 * 1024;

/** The default wash in miniature: the same three pastel blooms the page itself wears. */
const PASTEL_WASH =
  "radial-gradient(ellipse 60% 75% at 6% 48%, #ffe4e6, transparent), radial-gradient(ellipse 55% 65% at 94% 62%, #d1fae5, transparent), radial-gradient(ellipse 70% 75% at 64% 24%, #e0e7ff, transparent)";

function backdropProblem(file: File): string | null {
  const name = file.name.toLowerCase();
  // Some systems hand over files without a MIME type; fall back to the extension.
  const supported = file.type ? BACKDROP_TYPES.includes(file.type) : BACKDROP_EXTENSIONS.some((extension) => name.endsWith(extension));
  if (!supported) return "Choose a JPG, PNG or WebP image.";
  if (file.size > BACKDROP_MAX_BYTES) return `That image is ${formatBytes(file.size)}. Backgrounds can be up to 8 MB.`;
  return null;
}

function ActivePill({ busy }: { busy: boolean }) {
  return (
    <span className="absolute top-2 right-2 inline-flex items-center gap-1 rounded-full bg-primary py-0.5 pr-2.5 pl-1.5 text-[11px] font-bold text-on-primary shadow-card">
      {busy ? <Spinner className="size-3" /> : <Check className="size-3" strokeWidth={3} aria-hidden />}
      Active
    </span>
  );
}

function BackdropCard({
  name,
  caption,
  selected,
  busy,
  onSelect,
  children,
}: {
  name: string;
  caption: string;
  selected: boolean;
  busy: boolean;
  /** Omitted for members, who see the cards but can't change the choice. */
  onSelect?: () => void;
  children: ReactNode;
}) {
  const className = cx(
    "block w-full rounded-2xl border p-1.5 text-left transition",
    selected ? "border-accent bg-lilac ring-3 ring-accent/35" : "border-edge bg-soft",
  );
  const body = (
    <>
      <span className="relative block aspect-[2/1] overflow-hidden rounded-xl border border-edge bg-paper">
        {children}
        {selected && <ActivePill busy={busy} />}
      </span>
      <span className="block px-1.5 pt-2.5 pb-1">
        <span className="block truncate text-sm font-semibold text-ink">{name}</span>
        <span className="block truncate text-xs text-muted">{caption}</span>
      </span>
    </>
  );
  if (!onSelect) {
    return (
      <div role="listitem" aria-current={selected || undefined} className={className}>
        {body}
      </div>
    );
  }
  return (
    <button
      type="button"
      role="radio"
      aria-checked={selected}
      onClick={onSelect}
      className={cx(className, "cursor-pointer hover:border-accent active:scale-[.985]", !selected && "hover:-translate-y-0.5 hover:shadow-card")}
    >
      {body}
    </button>
  );
}

/** The admin's server settings, loaded once by the page and shared by every section that reads them. Members have none. */
type SettingsState = AsyncState<Settings | null>;

/** Folds what a save reported (or what is known to have changed) into the loaded settings. */
function mergeSettings({ setData }: SettingsState, patch: Partial<Settings>): void {
  setData((previous) => previous && { ...previous, ...patch });
}

const THEME_MODES: { id: Theme; label: string }[] = [
  { id: "light", label: "Light" },
  { id: "system", label: "System" },
  { id: "dark", label: "Dark" },
];

function ThemePickerSection() {
  const notify = useToast();
  const { theme, setTheme, palette, setPalette, resolvedDark } = useTheme();

  const pick = (id: ThemePaletteId, name: string) => {
    if (id === palette) return;
    setPalette(id);
    notify(`Theme: ${name}`, "success");
  };

  return (
    <Section
      icon={Sparkles}
      title="Color Theme"
      description="Personalize Bopfin's palette and liquid glass surfaces. Every theme supports both Light and Dark mode."
      action={<Segmented value={theme} onChange={(next) => setTheme(next as Theme)} options={THEME_MODES} label="Color mode" />}
    >
      <div className="grid grid-cols-1 gap-3.5 sm:grid-cols-2 lg:grid-cols-3" role="radiogroup" aria-label="Color theme">
        {THEMES.map((item) => {
          const selected = palette === item.id;
          const activeSwatches = resolvedDark ? item.swatches.dark : item.swatches.light;
          return (
            <button
              key={item.id}
              type="button"
              role="radio"
              aria-checked={selected}
              onClick={() => pick(item.id as ThemePaletteId, item.name)}
              className={cx(
                "group flex flex-col rounded-2xl border p-2 text-left transition cursor-pointer active:scale-[.985]",
                selected
                  ? "border-accent bg-lilac ring-3 ring-accent/35"
                  : "border-edge bg-soft hover:-translate-y-0.5 hover:border-accent hover:shadow-card",
              )}
            >
              <span className="relative block aspect-[16/10] w-full overflow-hidden rounded-xl border border-edge bg-paper">
                {item.preview ? (
                  <img
                    src={item.preview}
                    alt=""
                    loading="lazy"
                    draggable={false}
                    className="absolute inset-0 h-full w-full object-cover transition duration-300 group-hover:scale-[1.03]"
                  />
                ) : (
                  <span className="absolute inset-0 flex flex-col justify-between p-3" style={{ background: resolvedDark ? "#191922" : "#faf9f6" }}>
                    <span className="absolute inset-0 opacity-85" style={{ background: PASTEL_WASH, opacity: resolvedDark ? 0.22 : 0.85 }} />
                    <span className="relative flex items-center gap-1.5">
                      <span className="h-4 w-14 rounded-full border border-white/60 bg-white/75 shadow-sm backdrop-blur-sm" />
                      <span className="h-3.5 w-10 rounded-full bg-white/40" />
                    </span>
                    <span className="relative grid grid-cols-3 gap-2">
                      <span className="h-12 rounded-lg border border-black/5 bg-white/85 shadow-sm" />
                      <span className="h-12 rounded-lg border border-black/5 bg-white/85 shadow-sm" />
                      <span className="h-12 rounded-lg border border-black/5 bg-white/85 shadow-sm" />
                    </span>
                  </span>
                )}
                {selected && <ActivePill busy={false} />}
              </span>
              <span className="flex items-start justify-between gap-2 px-1.5 pt-2.5 pb-1">
                <span className="min-w-0">
                  <span className="block truncate text-sm font-semibold text-ink">{item.name}</span>
                  <span className="block truncate text-xs text-muted">{item.tagline}</span>
                </span>
                <span className="flex shrink-0 items-center gap-1 pt-0.5" aria-hidden>
                  {[activeSwatches.paper, activeSwatches.primary, activeSwatches.accent].map((hex, i) => (
                    <span
                      key={i}
                      className="size-3.5 rounded-full border border-black/15 shadow-xs"
                      style={{ backgroundColor: hex }}
                    />
                  ))}
                </span>
              </span>
            </button>
          );
        })}
      </div>
    </Section>
  );
}

function AppearanceSection({ settings }: { settings: SettingsState }) {
  const notify = useToast();
  const { isAdmin, system, patchSystem, refreshSystem } = useAuth();
  const preset = system?.background_preset ?? "default";
  const activeUrl = system?.background_url ?? null;
  const fileInput = useRef<HTMLInputElement | null>(null);
  const [pending, setPending] = useState<BackgroundPreset | null>(null);
  // `system` only reports the upload's URL while it is the active background. Remember it for
  // servers whose settings don't say what they retain.
  const [storedUrl, setStoredUrl] = useState<string | null>(activeUrl);
  const [uploading, setUploading] = useState<{ preview: string; progress: number } | null>(null);
  const [uploadError, setUploadError] = useState<string | null>(null);
  const [dragging, setDragging] = useState(false);
  const [removing, setRemoving] = useState(false);
  useEffect(() => {
    if (activeUrl) setStoredUrl(activeUrl);
  }, [activeUrl]);

  const customActive = preset === "custom";
  // The server keeps the upload while a scene is chosen, and the admin settings keep saying so:
  // after a reload the image can still be shown, switched back to, or removed.
  const retained = settings.data?.has_custom_background;
  const hasCustom = customActive || (retained ?? storedUrl !== null);
  const customUrl = (customActive ? activeUrl : null) ?? (retained === false ? null : (settings.data?.custom_background_url ?? storedUrl));
  const imageUrl = uploading?.preview ?? customUrl;
  const busy = pending !== null || uploading !== null;

  const choose = async (next: BackgroundPreset, label: string) => {
    if (busy || next === preset) return;
    const previous = { background_preset: preset, background_url: activeUrl };
    setPending(next);
    // Show the new background straight away; the save catches up behind it.
    patchSystem({ background_preset: next, background_url: next === "custom" ? customUrl : null });
    try {
      const saved = await api.updateSettings({ background_preset: next });
      if (saved?.background_preset) patchSystem({ background_preset: saved.background_preset, background_url: saved.background_url ?? null });
      mergeSettings(settings, saved ?? { background_preset: next });
      notify(`Background: ${label}`, "success");
      void refreshSystem();
    } catch (cause) {
      patchSystem(previous);
      // Rolling back drops any status read that was in flight, so ask again for the truth.
      void refreshSystem();
      notify(errorMessage(cause, "Couldn't change the background."), "error");
    } finally {
      setPending(null);
    }
  };

  const upload = async (file: File | undefined) => {
    if (!file || busy) return;
    const problem = backdropProblem(file);
    setUploadError(problem);
    if (problem) return;
    const preview = URL.createObjectURL(file);
    setUploading({ preview, progress: 0 });
    try {
      const result = await api.uploadBackdrop(file, (progress) => setUploading((current) => current && { ...current, progress }));
      patchSystem(result);
      // The image behind the old admin-only URL is gone; the next save reports the new one.
      mergeSettings(settings, { has_custom_background: true, custom_background_url: null, ...result });
      notify("Custom background uploaded", "success");
      void refreshSystem();
    } catch (cause) {
      setUploadError(errorMessage(cause, "Couldn't upload that image."));
    } finally {
      URL.revokeObjectURL(preview);
      setUploading(null);
    }
  };

  const remove = async () => {
    try {
      await api.deleteBackdrop();
      setStoredUrl(null);
      const reverted = customActive ? ({ background_preset: "default", background_url: null } as const) : null;
      if (reverted) patchSystem(reverted);
      mergeSettings(settings, { ...reverted, has_custom_background: false, custom_background_url: null });
      notify("Custom background removed", "success");
      void refreshSystem();
    } catch (cause) {
      notify(errorMessage(cause, "Couldn't remove the image."), "error");
    }
  };

  const onDrag = (event: DragEvent<HTMLButtonElement>) => {
    event.preventDefault();
    setDragging(true);
  };
  const onDragLeave = (event: DragEvent<HTMLButtonElement>) => {
    // Moving onto the zone's own children also fires `dragleave`.
    if (event.relatedTarget instanceof Node && event.currentTarget.contains(event.relatedTarget)) return;
    setDragging(false);
  };
  const onDrop = (event: DragEvent<HTMLButtonElement>) => {
    event.preventDefault();
    setDragging(false);
    void upload(event.dataTransfer.files[0]);
  };

  const percent = Math.round((uploading?.progress ?? 0) * 100);
  const cardProps = (id: BackgroundPreset, name: string) => ({
    name,
    selected: preset === id,
    busy: pending === id,
    onSelect: isAdmin ? () => void choose(id, name) : undefined,
  });

  return (
    <div className="space-y-6">
      <ThemePickerSection />
      <Section
        icon={Palette}
        title="Server Background"
        description={isAdmin ? "The scene behind every page. Everyone who signs in to this server sees your choice." : "The scene behind every page, chosen by this server's admin."}
      >
      <div className="grid grid-cols-2 gap-3 md:grid-cols-3" role={isAdmin ? "radiogroup" : "list"} aria-label="Server background">
        <BackdropCard {...cardProps("default", "Default Pastel")} caption="Bopfin's airy pastel wash">
          <span className="absolute inset-0 opacity-80 [[data-theme=dark]_&]:opacity-20" style={{ background: PASTEL_WASH }} />
        </BackdropCard>
        {BACKDROP_SCENES.map((scene) => (
          <BackdropCard key={scene.id} {...cardProps(scene.id, scene.name)} caption={scene.caption}>
            <img src={sceneSrc(scene.id)} alt="" loading="lazy" draggable={false} className={cx("absolute inset-0", SCENE_FIT)} />
          </BackdropCard>
        ))}
      </div>

      {(isAdmin || customActive) && (
        <div className="mt-6">
          <span className="field-label">Custom background image</span>
          <div className={cx("grid gap-3 rounded-2xl border p-3 transition", customActive ? "border-accent bg-lilac ring-3 ring-accent/35" : "border-edge bg-soft", imageUrl && "sm:grid-cols-[15rem_1fr]")}>
            {imageUrl && (
              <div className="relative aspect-[2/1] overflow-hidden rounded-xl border border-edge bg-paper sm:aspect-auto sm:min-h-32">
                <img src={imageUrl} alt="Custom background preview" className={cx("absolute inset-0 h-full w-full object-cover transition", uploading && "opacity-60")} />
                {customActive && !uploading && <ActivePill busy={pending === "custom"} />}
              </div>
            )}
            <div className="flex min-w-0 flex-col gap-3">
              {isAdmin ? (
                <>
                  <input
                    ref={fileInput}
                    type="file"
                    className="sr-only"
                    tabIndex={-1}
                    aria-hidden
                    accept={[...BACKDROP_EXTENSIONS, ...BACKDROP_TYPES].join(",")}
                    onChange={(event) => {
                      void upload(event.target.files?.[0]);
                      // Picking the same file again should still fire `change`.
                      event.target.value = "";
                    }}
                  />
                  <button
                    type="button"
                    // Never `disabled`: a disabled button ignores drops, and the browser would open the file instead.
                    aria-busy={uploading !== null}
                    onClick={() => !uploading && fileInput.current?.click()}
                    onDragEnter={onDrag}
                    onDragOver={onDrag}
                    onDragLeave={onDragLeave}
                    onDrop={onDrop}
                    className={cx(
                      "flex min-h-32 flex-1 flex-col items-center justify-center gap-1.5 rounded-xl border-2 border-dashed px-4 py-5 text-center transition",
                      uploading ? "cursor-progress" : "cursor-pointer",
                      dragging ? "border-accent bg-lilac" : "border-edge bg-card hover:border-accent",
                    )}
                  >
                    {uploading ? (
                      <>
                        <span className="text-sm font-semibold text-ink" aria-live="polite">
                          {percent < 100 ? `Uploading… ${percent}%` : "Finishing up…"}
                        </span>
                        <span className="mt-1 block h-1.5 w-full max-w-64 overflow-hidden rounded-full bg-soft" role="progressbar" aria-label="Upload progress" aria-valuemin={0} aria-valuemax={100} aria-valuenow={percent}>
                          <span className="progress-fill block h-full rounded-full transition-[width] duration-200" style={{ width: `${percent}%` }} />
                        </span>
                      </>
                    ) : (
                      <>
                        <span className="flex size-10 items-center justify-center rounded-xl bg-lilac text-violet">
                          <ImageUp className="size-5" aria-hidden />
                        </span>
                        <span className="text-sm font-semibold text-ink">
                          {dragging ? "Drop to upload" : hasCustom ? "Drop a new image here, or click to replace" : "Drop an image here, or click to browse"}
                        </span>
                        <span className="text-xs text-muted">JPG, PNG or WebP · up to 8 MB</span>
                      </>
                    )}
                  </button>
                  <p className="text-xs text-muted">When active, a custom background is visible on the sign-in screen too.</p>
                  <FormError message={uploadError} />
                  {hasCustom && !uploading && (
                    <div className="flex flex-wrap gap-2">
                      {!customActive && (
                        <button type="button" className="btn btn-primary cursor-pointer" disabled={busy} onClick={() => void choose("custom", "Custom image")}>
                          Use this image
                        </button>
                      )}
                      <button type="button" className="btn btn-danger cursor-pointer" disabled={busy} onClick={() => setRemoving(true)}>
                        <Trash2 className="size-4" aria-hidden />
                        Remove custom image
                      </button>
                    </div>
                  )}
                </>
              ) : (
                <p className="text-sm text-muted">This server uses an image its admin uploaded.</p>
              )}
            </div>
          </div>
        </div>
      )}

      {!isAdmin && <p className="mt-4 text-xs text-muted">Only admins can change the server background.</p>}

      {removing && (
        <ConfirmModal
          title="Remove the custom image?"
          message={customActive ? "The image is deleted from the server and everyone goes back to the Default Pastel background." : "The image is deleted from the server. The current background stays as it is."}
          confirmLabel="Remove image"
          onConfirm={remove}
          onClose={() => setRemoving(false)}
        />
      )}
      </Section>
    </div>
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

  const online = settings.online_metadata ?? true;

  return (
    <Section icon={KeyRound} title="Metadata" description="Posters, backdrops, synopses, ratings and episode details for your movies and shows.">
      <div className="mb-6 flex items-start justify-between gap-4 rounded-xl border border-edge bg-soft p-4">
        <div>
          <div id="online-metadata-label" className="text-sm font-semibold text-ink">
            Automatic posters &amp; metadata
          </div>
          <p id="online-metadata-hint" className="mt-1 text-xs leading-snug text-muted">
            Official movie and TV posters, backdrops, synopses and episode stills are fetched automatically from TVMaze, IMDb, Wikipedia and AniList — no API key required. Artwork and .nfo files next to your media always win. A TMDB key below is optional.
          </p>
        </div>
        <button
          type="button"
          role="switch"
          aria-checked={online}
          aria-labelledby="online-metadata-label"
          aria-describedby="online-metadata-hint"
          onClick={() => void save({ online_metadata: !online }, online ? "Automatic posters & metadata turned off" : "Automatic posters & metadata turned on — they arrive with the next scan")}
          className={cx(
            "relative mt-0.5 inline-flex h-6 w-11 shrink-0 cursor-pointer items-center rounded-full border transition",
            online ? "border-primary bg-primary" : "border-edge bg-card",
          )}
        >
          <span className={cx("inline-block size-4 rounded-full shadow-card transition", online ? "translate-x-6 bg-on-primary" : "translate-x-1 bg-muted")} aria-hidden />
        </button>
      </div>
      <div className="mb-4">
        <Pill tone={settings.tmdb_api_key_set ? "lossless" : "hires"}>{settings.tmdb_api_key_set ? "TMDB key configured" : "No TMDB key (optional)"}</Pill>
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

// ── Support ──────────────────────────────────────────────────────────────────

const SUPPORT_URL = "https://bopfin.com/support";
const SUPPORTER_KEY_PREFIX = "BOPFIN-SUP-";

const SUPPORTER_TIERS: Record<SupporterTier, { name: string; label: string; price: string; hint: string }> = {
  individual: { name: "Individual", label: "Individual Supporter", price: "$25", hint: "For you and your household" },
  server: { name: "Server", label: "Server Supporter", price: "$99", hint: "For a server shared with friends, family or a community" },
};

/** The thank-you card shown while a Supporter Key is active. */
function SupporterCard({ tier, name, issuedAt, action }: { tier: SupporterTier; name?: string | null; issuedAt?: string; action?: ReactNode }) {
  return (
    <div className="flex flex-wrap items-center gap-4 rounded-2xl border border-accent/25 bg-linear-to-br from-lilac to-mint p-4 sm:p-5">
      <span className="flex size-11 shrink-0 items-center justify-center rounded-full bg-card text-violet shadow-card">
        <Sparkles className="size-5" aria-hidden />
      </span>
      <div className="min-w-0 flex-1">
        <div className="font-display text-lg text-ink">Bopfin Supporter</div>
        <div className="mt-0.5 flex flex-wrap items-center gap-x-2 gap-y-1 text-sm text-ink/80">
          <Pill tone="hires">{SUPPORTER_TIERS[tier].label}</Pill>
          {name && <span className="truncate font-semibold">{name}</span>}
          {issuedAt && <span className="text-muted">since {formatDay(issuedAt)}</span>}
        </div>
      </div>
      {action}
    </div>
  );
}

/**
 * Supporter Keys are a thank-you, nothing more: every feature works without one. Admins can
 * activate or remove a key; members only see the card while the server has one.
 */
function SupportSection({ settings }: { settings: SettingsState }) {
  const notify = useToast();
  const { isAdmin, system, refreshSystem } = useAuth();
  const [key, setKey] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [removing, setRemoving] = useState(false);
  const supporter = settings.data?.supporter;
  const tier = isAdmin ? supporter?.tier : system?.supporter_tier;

  if (!isAdmin) {
    if (!tier) return null;
    return (
      <Section icon={Heart} title="Support" description="Bopfin is free and open source, made better by people who chip in.">
        <SupporterCard tier={tier} />
        <p className="mt-3 text-sm text-muted">This server supports Bopfin&rsquo;s development. Thank you!</p>
      </Section>
    );
  }

  const activate = async (event: FormEvent) => {
    event.preventDefault();
    const trimmed = key.trim();
    if (!trimmed.startsWith(SUPPORTER_KEY_PREFIX) || !trimmed.includes(".")) {
      setError(`That doesn't look like a Supporter Key. Keys start with ${SUPPORTER_KEY_PREFIX} — paste the whole key from your receipt email.`);
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const { supporter: info } = await api.activateSupporterKey(trimmed);
      mergeSettings(settings, { supporter: info });
      setKey("");
      notify("Supporter Key activated — thank you for supporting Bopfin!", "success");
      void refreshSystem();
    } catch (cause) {
      setError(errorMessage(cause, "Couldn't activate that key."));
    } finally {
      setBusy(false);
    }
  };

  const remove = async () => {
    try {
      await api.removeSupporterKey();
      mergeSettings(settings, { supporter: null });
      notify("Supporter Key removed", "success");
      void refreshSystem();
    } catch (cause) {
      notify(errorMessage(cause, "Couldn't remove the Supporter Key."), "error");
    }
  };

  return (
    <Section icon={Heart} title="Support" description="Optional. Nothing is locked, ever.">
      <p className="max-w-3xl text-sm leading-relaxed text-muted">
        Bopfin is 100% free and MIT-licensed — every feature (hardware transcoding, custom backgrounds, library-wide shuffle) is unlocked forever. If Bopfin sparks joy, you can support ongoing development with a one-time Supporter Key.
      </p>

      {!settings.data ? (
        <div className="skeleton mt-5 h-24 rounded-2xl" />
      ) : supporter ? (
        <div className="mt-5">
          <SupporterCard
            tier={supporter.tier}
            name={supporter.name}
            issuedAt={supporter.issued_at}
            action={
              <button type="button" className="btn btn-outline cursor-pointer text-xs" onClick={() => setRemoving(true)}>
                Remove key
              </button>
            }
          />
          <p className="mt-3 text-sm text-muted">Thank you for supporting Bopfin! The key is verified offline, right here on your server.</p>
        </div>
      ) : (
        <>
          <div className="mt-5 grid gap-3 sm:grid-cols-2">
            {(Object.keys(SUPPORTER_TIERS) as SupporterTier[]).map((id) => {
              const option = SUPPORTER_TIERS[id];
              return (
                <a
                  key={id}
                  href={SUPPORT_URL}
                  target="_blank"
                  rel="noopener noreferrer"
                  className="group flex cursor-pointer items-center justify-between gap-3 rounded-xl border border-edge bg-soft p-4 transition hover:border-accent"
                >
                  <div>
                    <div className="text-sm font-semibold text-ink">
                      {option.name} <span className="font-mono text-violet">{option.price}</span>
                    </div>
                    <div className="mt-0.5 text-xs text-muted">{option.hint} · one-time</div>
                  </div>
                  <ExternalLink className="size-4 shrink-0 text-muted transition group-hover:text-violet" aria-hidden />
                  <span className="sr-only">(opens in a new tab)</span>
                </a>
              );
            })}
          </div>

          <form onSubmit={(event) => void activate(event)} className="mt-5" noValidate>
            <label className="field-label" htmlFor="supporter-key">
              Supporter Key
            </label>
            <div className="flex flex-wrap gap-2">
              <input
                id="supporter-key"
                className="field min-w-0 flex-1 font-mono"
                value={key}
                onChange={(event) => {
                  setKey(event.target.value);
                  setError(null);
                }}
                placeholder={`${SUPPORTER_KEY_PREFIX}…`}
                autoComplete="off"
                spellCheck={false}
                aria-invalid={error !== null}
                aria-describedby={error ? "supporter-key-error" : undefined}
              />
              <button type="submit" className="btn btn-primary cursor-pointer" disabled={busy || !key.trim()}>
                {busy && <Spinner className="size-4" />}
                Activate key
              </button>
            </div>
            {error && (
              <div id="supporter-key-error" className="mt-2">
                <FormError message={error} />
              </div>
            )}
            <p className="mt-2 text-xs text-muted">Keys are checked offline — Bopfin never phones home.</p>
          </form>
        </>
      )}

      {removing && (
        <ConfirmModal
          title="Remove the Supporter Key?"
          message="Nothing changes in how Bopfin works — every feature stays unlocked. You can paste the key again at any time."
          confirmLabel="Remove key"
          onConfirm={remove}
          onClose={() => setRemoving(false)}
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

function AdminSettings({ settings }: { settings: SettingsState }) {
  const notify = useToast();
  const { refreshSystem } = useAuth();
  const { data, error, reload, setData } = settings;

  const save: SaveSettings = async (patch, message) => {
    try {
      const updated = await api.updateSettings(patch);
      // Servers may answer 204; fold the patch into what we already have in that case.
      setData((previous) => {
        // Merged, so facts a save doesn't repeat (the retained custom background) survive it.
        if (updated) return { ...previous, ...updated };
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
  // Only admins may read the server settings; members get the sections that work without them.
  const settings: SettingsState = useAsync((signal) => (isAdmin ? api.settings(signal) : Promise.resolve(null)), [isAdmin]);
  const [section, setSection] = useState("all");
  // Members only see the Support section while the server has a Supporter Key: never a nag.
  const showSupport = isAdmin || Boolean(system?.supporter_tier);
  const sections = [
    { id: "all", label: "All" },
    { id: "libraries", label: "Libraries" },
    { id: "appearance", label: "Appearance" },
    ...(isAdmin ? [{ id: "server", label: "Server" }] : []),
    { id: "playback", label: "Playback" },
    { id: "account", label: "Account" },
    ...(showSupport ? [{ id: "support", label: "Support" }] : []),
  ];
  // A section that went away (the Support card for members, once a key is removed) falls back to all.
  const current = sections.some((option) => option.id === section) ? section : "all";
  const hidden = (id: string) => current !== "all" && current !== id;

  return (
    <div className="animate-fade-in mx-auto max-w-5xl px-4 pt-8 pb-16 md:px-8">
      <h1 className="font-display text-3xl text-ink md:text-4xl">Settings</h1>
      <p className="mt-1 text-sm text-muted">
        {system?.server_name ?? "Bopfin"}
        {system && ` · version ${system.version}`}
      </p>
      <div className="mt-6">
        <Segmented value={current} options={sections} onChange={setSection} label="Settings sections" />
      </div>
      {/* Keep forms mounted so changing sections preserves unsaved edits. */}
      <div className="mt-6 grid grid-cols-1 gap-6">
        <div hidden={hidden("libraries")}><LibrariesSection /></div>
        <div hidden={hidden("appearance")}><AppearanceSection settings={settings} /></div>
        {isAdmin && <div hidden={hidden("server")} className="space-y-6"><AdminSettings settings={settings} /></div>}
        <div hidden={hidden("playback")}><PlaybackSection /></div>
        <div hidden={hidden("account")}><AccountSection /></div>
        {showSupport && <div hidden={hidden("support")}><SupportSection settings={settings} /></div>}
      </div>
    </div>
  );
}
