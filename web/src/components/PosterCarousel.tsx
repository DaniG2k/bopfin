import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { ChevronLeft, ChevronRight } from "lucide-react";
import { Link } from "../lib/router";
import { cx } from "./ui";

/** Card widths shared by every row so rails line up across the page. */
export const RAIL_POSTER = "w-[38vw] sm:w-40 md:w-44 xl:w-48 2xl:w-52";
export const RAIL_LANDSCAPE = "w-[72vw] sm:w-72 xl:w-80";

interface PosterCarouselProps {
  title: string;
  /** Optional "see all" destination. */
  to?: string;
  children: ReactNode;
  className?: string;
}

/** A titled horizontal rail with snap scrolling and edge paddles, Netflix-style. */
export function PosterCarousel({ title, to, children, className }: PosterCarouselProps) {
  const scroller = useRef<HTMLDivElement | null>(null);
  const [edges, setEdges] = useState({ left: false, right: false });

  const measure = useCallback(() => {
    const node = scroller.current;
    if (!node) return;
    const left = node.scrollLeft > 8;
    const right = node.scrollLeft + node.clientWidth < node.scrollWidth - 8;
    setEdges((previous) => (previous.left === left && previous.right === right ? previous : { left, right }));
  }, []);

  useEffect(() => {
    const node = scroller.current;
    if (!node) return;
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(node);
    for (const child of Array.from(node.children)) observer.observe(child);
    return () => observer.disconnect();
  }, [measure, children]);

  const page = (direction: -1 | 1) => {
    const node = scroller.current;
    if (!node) return;
    node.scrollBy({ left: direction * node.clientWidth * 0.86, behavior: "smooth" });
  };

  return (
    <section className={cx("group/rail relative", className)}>
      <div className="mb-1 flex items-baseline justify-between gap-4 px-4 md:px-12">
        <h2 className="section-title">
          {to ? (
            <Link to={to} className="group/title inline-flex items-center gap-1 transition hover:text-violet">
              {title}
              <ChevronRight className="size-4 -translate-x-1 text-violet opacity-0 transition group-hover/title:translate-x-0 group-hover/title:opacity-100" aria-hidden />
            </Link>
          ) : (
            title
          )}
        </h2>
      </div>

      <div className="relative">
        <div
          ref={scroller}
          onScroll={measure}
          className="no-scrollbar flex snap-x snap-proximity scroll-px-4 gap-2.5 overflow-x-auto scroll-smooth px-4 py-4 md:scroll-px-12 md:gap-3 md:px-12"
        >
          {children}
        </div>

        {(["left", "right"] as const).map((side) => (
          <button
            key={side}
            type="button"
            tabIndex={-1}
            aria-label={side === "left" ? `Scroll ${title} back` : `Scroll ${title} forward`}
            onClick={() => page(side === "left" ? -1 : 1)}
            className={cx(
              "absolute inset-y-4 z-20 hidden w-12 cursor-pointer items-center justify-center text-ink opacity-0 transition duration-200 md:flex",
              side === "left" ? "left-0 bg-gradient-to-r from-paper via-paper/70 to-transparent" : "right-0 bg-gradient-to-l from-paper via-paper/70 to-transparent",
              edges[side] ? "group-hover/rail:opacity-100" : "pointer-events-none",
            )}
          >
            {side === "left" ? <ChevronLeft className="size-8 transition hover:scale-125" aria-hidden /> : <ChevronRight className="size-8 transition hover:scale-125" aria-hidden />}
          </button>
        ))}
      </div>
    </section>
  );
}
