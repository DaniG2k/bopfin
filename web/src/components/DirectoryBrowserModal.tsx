import { useEffect, useState } from "react";
import { ChevronRight, CornerLeftUp, Folder, FolderOpen, HardDrive } from "lucide-react";
import { api, errorMessage } from "../api/client";
import type { FsBrowseResponse } from "../api/types";
import { FormError, Modal, ModalHeader, Spinner } from "./ui";

interface DirectoryBrowserModalProps {
  /** Folder to open first; falls back to the filesystem root. */
  initialPath?: string;
  onSelect: (path: string) => void;
  onClose: () => void;
}

/** Splits `/media/movies` into clickable crumbs (`/`, `/media`, `/media/movies`). Handles Windows drives too. */
function breadcrumbs(path: string): { label: string; path: string }[] {
  const separator = path.includes("\\") ? "\\" : "/";
  const parts = path.split(separator).filter(Boolean);
  const absolute = path.startsWith(separator);
  const crumbs = absolute ? [{ label: separator, path: separator }] : [];
  let walked = absolute ? "" : null;
  for (const part of parts) {
    walked = walked === null ? part : `${walked}${separator}${part}`;
    crumbs.push({ label: part, path: walked });
  }
  return crumbs;
}

/** Server-side folder picker for admins (`GET /filesystem/browse`). */
export function DirectoryBrowserModal({ initialPath, onSelect, onClose }: DirectoryBrowserModalProps) {
  const [listing, setListing] = useState<FsBrowseResponse | null>(null);
  const [requested, setRequested] = useState(initialPath?.trim() || "/");
  const [manual, setManual] = useState(initialPath?.trim() || "/");
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    api
      .browse(requested, { quiet: true })
      .then((response) => {
        if (cancelled) return;
        setListing(response);
        setManual(response.path);
        setError(null);
      })
      .catch((cause: unknown) => {
        if (cancelled) return;
        setError(errorMessage(cause, "That folder can't be opened."));
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [requested]);

  const folders = listing?.entries.filter((entry) => entry.is_dir) ?? [];
  const fileCount = (listing?.entries.length ?? 0) - folders.length;
  const currentPath = listing?.path ?? requested;

  return (
    <Modal onClose={onClose} label="Choose a folder" className="max-w-xl" layer="z-[75]">
      <ModalHeader title="Choose a folder" subtitle="Browse the server's filesystem and pick where this library lives." onClose={onClose} />

      <form
        className="flex gap-2 px-5 pt-4"
        onSubmit={(event) => {
          event.preventDefault();
          if (manual.trim()) setRequested(manual.trim());
        }}
      >
        <div className="relative min-w-0 flex-1">
          <HardDrive className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted" aria-hidden />
          <input className="field pl-9 font-mono text-[13px]" value={manual} onChange={(event) => setManual(event.target.value)} aria-label="Folder path" spellCheck={false} autoComplete="off" />
        </div>
        <button type="submit" className="btn btn-outline cursor-pointer">
          Go
        </button>
      </form>

      <nav className="no-scrollbar flex items-center gap-0.5 overflow-x-auto px-5 pt-3 text-xs text-muted" aria-label="Path">
        {breadcrumbs(currentPath).map((crumb, index, all) => (
          <span key={crumb.path} className="flex shrink-0 items-center gap-0.5">
            {index > 0 && <ChevronRight className="size-3 text-muted" aria-hidden />}
            <button
              type="button"
              onClick={() => setRequested(crumb.path)}
              className={`cursor-pointer rounded px-1.5 py-0.5 font-mono transition hover:bg-lilac hover:text-violet ${index === all.length - 1 ? "text-ink" : ""}`}
            >
              {crumb.label}
            </button>
          </span>
        ))}
      </nav>

      <div className="px-5 pt-3">
        <FormError message={error} />
      </div>

      <div className="relative mx-5 mt-3 h-72 overflow-y-auto rounded-xl border border-edge bg-soft">
        {loading && (
          <div className="absolute inset-0 z-10 flex items-center justify-center bg-soft">
            <Spinner className="size-6 text-muted" />
          </div>
        )}
        <ul className="p-1.5">
          {listing?.parent && (
            <li>
              <button type="button" onClick={() => setRequested(listing.parent ?? "/")} className="menu-item font-mono text-[13px] text-muted">
                <CornerLeftUp className="size-4 shrink-0" aria-hidden />
                ..
              </button>
            </li>
          )}
          {folders.map((entry) => (
            <li key={entry.path}>
              <button type="button" onClick={() => setRequested(entry.path)} className="menu-item text-[13px]">
                <Folder className="size-4 shrink-0 text-violet" aria-hidden />
                <span className="min-w-0 flex-1 truncate">{entry.name}</span>
                <ChevronRight className="size-4 shrink-0 text-muted" aria-hidden />
              </button>
            </li>
          ))}
          {listing && folders.length === 0 && !loading && <li className="px-3 py-8 text-center text-sm text-muted">No sub-folders here.</li>}
        </ul>
      </div>

      <div className="flex flex-wrap items-center justify-between gap-3 px-5 py-4">
        <p className="min-w-0 text-xs text-muted">
          {listing ? `${folders.length} folder${folders.length === 1 ? "" : "s"}${fileCount > 0 ? ` · ${fileCount} file${fileCount === 1 ? "" : "s"}` : ""}` : " "}
        </p>
        <div className="flex gap-2">
          <button type="button" className="btn btn-outline cursor-pointer" onClick={onClose}>
            Cancel
          </button>
          <button
            type="button"
            className="btn btn-primary cursor-pointer"
            disabled={!manual.trim()}
            onClick={() => {
              // If browsing is unavailable the typed path is still accepted as-is.
              onSelect(listing && !error ? listing.path : manual.trim());
              onClose();
            }}
          >
            <FolderOpen className="size-4" aria-hidden />
            Use this folder
          </button>
        </div>
      </div>
    </Modal>
  );
}
