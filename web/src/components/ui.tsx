import { GlidePill } from "./GlidePill";
import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type CSSProperties,
  type KeyboardEvent as ReactKeyboardEvent,
  type PointerEvent as ReactPointerEvent,
  type ReactNode,
} from "react";
import { createPortal } from "react-dom";
import { ChevronDown, Heart, LoaderCircle, Search, TriangleAlert, X, type LucideIcon } from "lucide-react";
import { clamp } from "../lib/format";
import { useFavorite, type FavoriteKind } from "../lib/favorites";
import { useOutsideClick, useScrollLock } from "../lib/hooks";
import { useToast } from "../context/ToastContext";

export function cx(...parts: (string | false | null | undefined)[]): string {
  return parts.filter(Boolean).join(" ");
}

// ── Escape handling ──────────────────────────────────────────────────────────
// Overlays stack (player over modal over page); Escape only ever closes the top one.

const escapeStack: { current: () => void }[] = [];

window.addEventListener("keydown", (event) => {
  if (event.key !== "Escape" || event.defaultPrevented) return;
  const top = escapeStack[escapeStack.length - 1];
  if (!top) return;
  event.preventDefault();
  top.current();
});

export function useEscape(handler: () => void, active = true): void {
  const ref = useRef(handler);
  ref.current = handler;
  useEffect(() => {
    if (!active) return;
    escapeStack.push(ref);
    return () => {
      const index = escapeStack.indexOf(ref);
      if (index !== -1) escapeStack.splice(index, 1);
    };
  }, [active]);
}

// ── Small pieces ─────────────────────────────────────────────────────────────

export function Spinner({ className = "size-5" }: { className?: string }) {
  return <LoaderCircle className={cx("animate-spin", className)} aria-hidden />;
}

export type PillTone = "neutral" | "lossless" | "hires" | "lossy" | "crimson" | "solid";

const PILL_TONES: Record<PillTone, string> = {
  neutral: "border-edge bg-soft text-ink",
  lossless: "border-green/20 bg-mint text-green",
  hires: "border-accent/25 bg-lilac text-violet",
  lossy: "border-edge bg-soft text-muted",
  crimson: "border-rose/25 bg-blush text-danger",
  solid: "border-transparent bg-ink text-card",
};

/** Small technical badge: `4K`, `HDR`, `FLAC 96kHz`. */
export function Pill({ children, tone = "neutral", title }: { children: ReactNode; tone?: PillTone; title?: string }) {
  return (
    <span
      title={title}
      className={cx(
        "inline-flex items-center rounded-full border px-2 py-px font-mono text-[10px] leading-4 font-semibold tracking-wider whitespace-nowrap uppercase",
        PILL_TONES[tone],
      )}
    >
      {children}
    </span>
  );
}

export function EmptyState({
  icon: Icon,
  title,
  message,
  action,
}: {
  icon: LucideIcon;
  title: string;
  message?: string;
  action?: ReactNode;
}) {
  return (
    <div className="animate-fade-in flex flex-col items-center justify-center px-6 py-20 text-center">
      <div className="mb-5 flex size-16 items-center justify-center rounded-2xl border border-edge bg-lilac">
        <Icon className="size-7 text-muted" aria-hidden />
      </div>
      <h3 className="font-display text-xl text-ink">{title}</h3>
      {message && <p className="mt-2 max-w-md text-sm leading-relaxed text-muted">{message}</p>}
      {action && <div className="mt-6">{action}</div>}
    </div>
  );
}

export function ErrorState({ message, onRetry }: { message: string; onRetry?: () => void }) {
  return (
    <EmptyState
      icon={TriangleAlert}
      title="Something went wrong"
      message={message}
      action={
        onRetry && (
          <button type="button" className="btn btn-outline cursor-pointer" onClick={onRetry}>
            Try again
          </button>
        )
      }
    />
  );
}

/** Inline form error. */
export function FormError({ message }: { message: string | null }) {
  if (!message) return null;
  return (
    <p className="flex items-start gap-2 rounded-lg border border-rose/25 bg-blush px-3 py-2 text-sm text-danger" role="alert">
      <TriangleAlert className="mt-0.5 size-4 shrink-0 text-danger" aria-hidden />
      {message}
    </p>
  );
}

export function Segmented<T extends string>({
  value,
  options,
  onChange,
  label,
}: {
  value: T;
  options: { id: T; label: string; icon?: LucideIcon; title?: string }[];
  onChange: (value: T) => void;
  label: string;
}) {
  return (
    <div className="switch no-scrollbar overflow-x-auto" role="radiogroup" aria-label={label}>
      <GlidePill value={value} />
      {options.map(({ id, label: text, icon: Icon, title }) => (
        <button
          key={id}
          type="button"
          role="radio"
          aria-checked={value === id}
          title={title}
          onClick={() => onChange(id)}
        >
          {Icon && <Icon className="size-3.5" aria-hidden />}
          {text}
        </button>
      ))}
    </div>
  );
}

export function FavoriteButton({
  kind,
  id,
  initial,
  className = "icon-btn",
  iconClassName = "size-[18px]",
}: {
  kind: FavoriteKind;
  id: string;
  initial: boolean;
  className?: string;
  iconClassName?: string;
}) {
  const notify = useToast();
  const [favorite, toggle] = useFavorite(kind, id, initial);
  return (
    <button
      type="button"
      className={cx(className, "favorite cursor-pointer")}
      aria-pressed={favorite}
      aria-label={favorite ? "Remove from favorites" : "Add to favorites"}
      title={favorite ? "Remove from favorites" : "Add to favorites"}
      onClick={(event) => {
        event.stopPropagation();
        void toggle().then((ok) => {
          if (!ok) notify("Couldn't update favorites.", "error");
        });
      }}
    >
      <Heart className={cx(iconClassName, "transition", favorite && "fill-current")} aria-hidden />
    </button>
  );
}

export function SearchField({
  value,
  onChange,
  placeholder,
  className,
}: {
  value: string;
  onChange: (value: string) => void;
  placeholder: string;
  className?: string;
}) {
  return (
    <div className={cx("relative", className)}>
      <Search className="pointer-events-none absolute top-1/2 left-3.5 size-4 -translate-y-1/2 text-muted" aria-hidden />
      <input
        type="search"
        className="field rounded-full px-10 [&::-webkit-search-cancel-button]:hidden"
        value={value}
        onChange={(event) => onChange(event.target.value)}
        placeholder={placeholder}
        aria-label={placeholder}
        spellCheck={false}
        autoComplete="off"
      />
      {value && (
        <button type="button" className="icon-btn absolute top-1/2 right-1.5 size-7 -translate-y-1/2 cursor-pointer" onClick={() => onChange("")} aria-label="Clear search">
          <X className="size-3.5" aria-hidden />
        </button>
      )}
    </div>
  );
}

export function SelectField<T extends string>({
  value,
  options,
  onChange,
  label,
  className,
}: {
  value: T;
  options: { id: T; label: string }[];
  onChange: (value: T) => void;
  label: string;
  className?: string;
}) {
  return (
    <div className={cx("relative", className)}>
      <select
        className="field cursor-pointer appearance-none rounded-full py-2.5 pr-9 pl-4"
        value={value}
        onChange={(event) => onChange(event.target.value as T)}
        aria-label={label}
      >
        {options.map((option) => (
          <option key={option.id} value={option.id}>
            {option.label}
          </option>
        ))}
      </select>
      <ChevronDown className="pointer-events-none absolute top-1/2 right-3 size-4 -translate-y-1/2 text-muted" aria-hidden />
    </div>
  );
}

/** Horizontally scrolling filter chips; `""` is the "everything" chip. */
export function ChipRow({
  value,
  options,
  onChange,
  allLabel = "All",
  label,
}: {
  value: string;
  options: { id: string; label: string; count?: number }[];
  onChange: (value: string) => void;
  allLabel?: string;
  label: string;
}) {
  return (
    <div className="no-scrollbar -mx-4 flex gap-2 overflow-x-auto px-4 md:-mx-12 md:px-12" role="radiogroup" aria-label={label}>
      {[{ id: "", label: allLabel }, ...options].map((option) => (
        <button
          key={option.id}
          type="button"
          role="radio"
          aria-checked={value === option.id}
          onClick={() => onChange(option.id)}
          className={cx("chip cursor-pointer", value === option.id && "chip-active")}
        >
          {option.label}
          {"count" in option && option.count !== undefined && <span className="font-mono text-[11px]">{option.count.toLocaleString()}</span>}
        </button>
      ))}
    </div>
  );
}

// ── Modal ────────────────────────────────────────────────────────────────────

export function Modal({
  onClose,
  children,
  label,
  className = "max-w-lg",
  align = "center",
  layer = "z-[70]",
}: {
  onClose: () => void;
  children: ReactNode;
  label: string;
  className?: string;
  align?: "center" | "top";
  layer?: string;
}) {
  useScrollLock();
  useEscape(onClose);
  return createPortal(
    <div className={cx("fixed inset-0 overflow-y-auto overscroll-contain", layer)} role="dialog" aria-modal="true" aria-label={label}>
      <div className="animate-fade-in fixed inset-0 bg-theater/45 backdrop-blur-sm" aria-hidden />
      <div
        className={cx("relative flex min-h-full justify-center p-3 sm:p-6", align === "center" ? "items-center" : "items-start sm:pt-[7vh]")}
        onPointerDown={(event) => {
          if (event.target === event.currentTarget) onClose();
        }}
      >
        <div className={cx("animate-pop relative w-full rounded-3xl border border-edge bg-card shadow-panel", className)}>
          {children}
        </div>
      </div>
    </div>,
    document.body,
  );
}

export function ModalHeader({ title, subtitle, onClose }: { title: string; subtitle?: string; onClose: () => void }) {
  return (
    <div className="flex items-start justify-between gap-4 border-b border-edge px-5 py-4">
      <div className="min-w-0">
        <h2 className="font-display text-lg text-ink">{title}</h2>
        {subtitle && <p className="mt-0.5 text-sm text-muted">{subtitle}</p>}
      </div>
      <button type="button" className="icon-btn -mr-2 cursor-pointer" onClick={onClose} aria-label="Close">
        <X className="size-5" aria-hidden />
      </button>
    </div>
  );
}

// ── Dropdown menu (portalled so it is never clipped by scroll containers) ─────

export function Dropdown({
  trigger,
  children,
  align = "end",
  panelClassName,
}: {
  trigger: (props: { open: boolean; toggle: () => void }) => ReactNode;
  children: (close: () => void) => ReactNode;
  align?: "start" | "end";
  panelClassName?: string;
}) {
  const [open, setOpen] = useState(false);
  const [style, setStyle] = useState<CSSProperties>({ visibility: "hidden" });
  const anchorRef = useRef<HTMLSpanElement | null>(null);
  const panelRef = useRef<HTMLDivElement | null>(null);
  const close = () => setOpen(false);

  useOutsideClick([anchorRef, panelRef], close, open);
  useEscape(close, open);

  useLayoutEffect(() => {
    if (!open) {
      setStyle({ visibility: "hidden" });
      return;
    }
    const anchor = anchorRef.current?.getBoundingClientRect();
    const panel = panelRef.current;
    if (!anchor || !panel) return;
    const { offsetWidth: width, offsetHeight: height } = panel;
    const left = clamp(align === "end" ? anchor.right - width : anchor.left, 8, Math.max(8, window.innerWidth - width - 8));
    const below = anchor.bottom + 6;
    const top = below + height > window.innerHeight - 8 ? Math.max(8, anchor.top - height - 6) : below;
    setStyle({ left, top });
  }, [open, align]);

  useEffect(() => {
    if (!open) return;
    const onScroll = (event: Event) => {
      if (event.target instanceof Node && panelRef.current?.contains(event.target)) return;
      setOpen(false);
    };
    window.addEventListener("scroll", onScroll, true);
    window.addEventListener("resize", close);
    return () => {
      window.removeEventListener("scroll", onScroll, true);
      window.removeEventListener("resize", close);
    };
  }, [open]);

  return (
    <span ref={anchorRef} className="inline-flex" onClick={(event) => event.stopPropagation()}>
      {trigger({ open, toggle: () => setOpen((value) => !value) })}
      {open &&
        createPortal(
          <div
            ref={panelRef}
            role="menu"
            style={style}
            className={cx("menu-panel fixed z-[90] max-h-[70vh] overflow-y-auto", panelClassName)}
            onClick={(event) => event.stopPropagation()}
          >
            {children(close)}
          </div>,
          document.body,
        )}
    </span>
  );
}

export function MenuItem({
  icon: Icon,
  children,
  onSelect,
  active,
  danger,
  hint,
  disabled,
}: {
  icon?: LucideIcon;
  children: ReactNode;
  onSelect: () => void;
  active?: boolean;
  danger?: boolean;
  hint?: string;
  disabled?: boolean;
}) {
  return (
    <button
      type="button"
      role="menuitem"
      disabled={disabled}
      onClick={onSelect}
      className={cx("menu-item", active && "bg-lilac text-violet", danger && "text-danger hover:text-danger")}
    >
      {Icon && <Icon className="size-4 shrink-0 opacity-80" aria-hidden />}
      <span className="min-w-0 flex-1">
        <span className="block truncate">{children}</span>
        {hint && <span className="block truncate text-xs text-muted">{hint}</span>}
      </span>
      {active && <span className="size-1.5 shrink-0 rounded-full bg-violet" aria-hidden />}
    </button>
  );
}

export function MenuLabel({ children }: { children: ReactNode }) {
  return <div className="px-3 pt-2 pb-1 text-[11px] font-semibold tracking-wider text-muted uppercase">{children}</div>;
}

// ── Scrubber (seek bars and volume) ──────────────────────────────────────────

export function Scrubber({
  value,
  max,
  buffered = 0,
  onSeek,
  live = false,
  tooltip,
  label,
  className,
  fillClassName = "progress-fill",
  keyStep,
  disabled = false,
}: {
  value: number;
  max: number;
  buffered?: number;
  /** Called on release, or continuously while dragging when `live` is set. */
  onSeek: (value: number) => void;
  live?: boolean;
  /** Formats the hover bubble; omit for no bubble. */
  tooltip?: (value: number) => string;
  label: string;
  className?: string;
  fillClassName?: string;
  keyStep?: number;
  disabled?: boolean;
}) {
  const trackRef = useRef<HTMLDivElement | null>(null);
  const [drag, setDrag] = useState<number | null>(null);
  const [hover, setHover] = useState<{ x: number; value: number } | null>(null);
  const safeMax = Number.isFinite(max) && max > 0 ? max : 0;
  const usable = !disabled && safeMax > 0;
  const shown = drag ?? value;
  const percent = (amount: number) => `${safeMax ? clamp(amount / safeMax, 0, 1) * 100 : 0}%`;

  const locate = (clientX: number) => {
    const rect = trackRef.current?.getBoundingClientRect();
    if (!rect || rect.width === 0) return { x: 0, value: 0 };
    const ratio = clamp((clientX - rect.left) / rect.width, 0, 1);
    return { x: ratio * rect.width, value: ratio * safeMax };
  };

  const onPointerDown = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (!usable || event.button !== 0) return;
    event.currentTarget.setPointerCapture(event.pointerId);
    const at = locate(event.clientX);
    setDrag(at.value);
    setHover(at);
    if (live) onSeek(at.value);
  };

  const onPointerMove = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (!usable) return;
    const at = locate(event.clientX);
    setHover(at);
    if (drag !== null) {
      setDrag(at.value);
      if (live) onSeek(at.value);
    }
  };

  const onPointerUp = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (drag === null) return;
    if (!live) onSeek(locate(event.clientX).value);
    setDrag(null);
    if (event.pointerType !== "mouse") setHover(null);
  };

  const onKeyDown = (event: ReactKeyboardEvent<HTMLDivElement>) => {
    if (!usable) return;
    const step = keyStep ?? safeMax / 20;
    if (event.key === "ArrowRight" || event.key === "ArrowUp") onSeek(clamp(value + step, 0, safeMax));
    else if (event.key === "ArrowLeft" || event.key === "ArrowDown") onSeek(clamp(value - step, 0, safeMax));
    else return;
    event.preventDefault();
    event.stopPropagation();
  };

  return (
    <div
      ref={trackRef}
      role="slider"
      tabIndex={usable ? 0 : -1}
      aria-label={label}
      aria-valuemin={0}
      aria-valuemax={Math.round(safeMax * 100) / 100}
      aria-valuenow={Math.round(shown * 100) / 100}
      aria-valuetext={tooltip ? tooltip(shown) : undefined}
      aria-disabled={!usable}
      className={cx("group/scrub relative flex h-4 touch-none items-center select-none", !usable && "cursor-default", className)}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={onPointerUp}
      onPointerCancel={() => setDrag(null)}
      onPointerLeave={() => drag === null && setHover(null)}
      onKeyDown={onKeyDown}
    >
      <div className={cx("relative h-1 w-full overflow-hidden rounded-full bg-edge transition-[height] duration-150", usable && "group-hover/scrub:h-1.5", drag !== null && "h-1.5")}>
        <div className="absolute inset-y-0 left-0 bg-muted/30" style={{ width: percent(buffered) }} />
        <div className={cx("absolute inset-y-0 left-0", fillClassName)} style={{ width: percent(shown) }} />
      </div>
      {usable && (
        <div
          className={cx(
            "pointer-events-none absolute top-1/2 size-3.5 -translate-x-1/2 -translate-y-1/2 rounded-full bg-violet shadow-md transition-transform duration-150",
            drag !== null ? "scale-100" : "scale-0 group-hover/scrub:scale-100 group-focus-visible/scrub:scale-100",
          )}
          style={{ left: percent(shown) }}
        />
      )}
      {tooltip && hover && usable && (
        <div
          className="pointer-events-none absolute bottom-full mb-2 -translate-x-1/2 rounded-md bg-ink px-2 py-1 font-mono text-[11px] font-medium text-card shadow-lg"
          style={{ left: hover.x }}
        >
          {tooltip(hover.value)}
        </div>
      )}
    </div>
  );
}
