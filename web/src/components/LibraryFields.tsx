import { useState } from "react";
import { Clapperboard, FolderSearch, Music, Tv, type LucideIcon } from "lucide-react";
import type { LibraryInput, LibraryKind } from "../api/types";
import { DirectoryBrowserModal } from "./DirectoryBrowserModal";
import { cx } from "./ui";

export const LIBRARY_KINDS: { id: LibraryKind; label: string; icon: LucideIcon; defaultName: string; hint: string }[] = [
  { id: "movies", label: "Movies", icon: Clapperboard, defaultName: "Movies", hint: "Feature films, one file or folder per title" },
  { id: "tv", label: "TV Shows", icon: Tv, defaultName: "TV Shows", hint: "Series organised by show and season" },
  { id: "music", label: "Music", icon: Music, defaultName: "Music", hint: "Albums and tracks: FLAC, ALAC, MP3, Opus…" },
];

export function libraryKindMeta(kind: LibraryKind) {
  return LIBRARY_KINDS.find((entry) => entry.id === kind) ?? LIBRARY_KINDS[0];
}

interface LibraryFieldsProps {
  value: LibraryInput;
  onChange: (value: LibraryInput) => void;
  idPrefix: string;
  /**
   * Offer the server-side folder picker. It needs a signed-in admin, so the setup wizard
   * (which runs before any account exists) turns it off and the path is typed by hand.
   */
  browsable?: boolean;
}

/** Name / kind / folder editor shared by the setup wizard and Settings → Libraries. */
export function LibraryFields({ value, onChange, idPrefix, browsable = true }: LibraryFieldsProps) {
  const [browsing, setBrowsing] = useState(false);
  const isDefaultName = value.name === "" || LIBRARY_KINDS.some((kind) => kind.defaultName === value.name);

  return (
    <div className="grid gap-4 sm:grid-cols-2">
      <div className="sm:col-span-2">
        <span className="field-label">Type</span>
        <div className="grid grid-cols-3 gap-2" role="radiogroup" aria-label="Library type">
          {LIBRARY_KINDS.map(({ id, label, icon: Icon, defaultName, hint }) => (
            <button
              key={id}
              type="button"
              role="radio"
              aria-checked={value.kind === id}
              title={hint}
              // Keep the name in step with the type until the user writes their own.
              onClick={() => onChange({ ...value, kind: id, name: isDefaultName ? defaultName : value.name })}
              className={cx(
                "flex cursor-pointer flex-col items-center gap-1.5 rounded-xl border px-3 py-3 text-sm font-semibold transition",
                value.kind === id ? "border-accent bg-lilac text-ink" : "border-edge bg-soft text-muted hover:border-accent hover:text-violet",
              )}
            >
              <Icon className="size-5" aria-hidden />
              {label}
            </button>
          ))}
        </div>
      </div>

      <div>
        <label className="field-label" htmlFor={`${idPrefix}-name`}>
          Name
        </label>
        <input id={`${idPrefix}-name`} className="field" value={value.name} onChange={(event) => onChange({ ...value, name: event.target.value })} placeholder={libraryKindMeta(value.kind).defaultName} />
      </div>

      <div>
        <label className="field-label" htmlFor={`${idPrefix}-path`}>
          Folder on the server
        </label>
        <div className="flex gap-2">
          <input
            id={`${idPrefix}-path`}
            className="field min-w-0 flex-1 font-mono text-[13px]"
            value={value.path}
            onChange={(event) => onChange({ ...value, path: event.target.value })}
            placeholder="/media/movies"
            spellCheck={false}
            autoComplete="off"
          />
          {browsable && (
            <button type="button" className="btn btn-outline shrink-0 cursor-pointer" onClick={() => setBrowsing(true)}>
              <FolderSearch className="size-4" aria-hidden />
              Browse
            </button>
          )}
        </div>
      </div>

      {browsable && browsing && <DirectoryBrowserModal initialPath={value.path} onSelect={(path) => onChange({ ...value, path })} onClose={() => setBrowsing(false)} />}
    </div>
  );
}
