import { useLayoutEffect, useRef } from "react";

/** Measure in the scroll container's coordinate system, including after fonts load. */
export function GlidePill({ value }: { value: string }) {
  const ref = useRef<HTMLSpanElement>(null);
  useLayoutEffect(() => {
    const pill = ref.current;
    const group = pill?.parentElement;
    if (!pill || !group) return;
    const selected = group.querySelector<HTMLElement>(':scope > [aria-current], :scope > [aria-checked="true"]');
    if (!selected) {
      pill.style.opacity = "0";
      return;
    }
    const place = () => {
      pill.style.transform = `translate(${selected.offsetLeft}px, ${selected.offsetTop}px)`;
      pill.style.width = `${selected.offsetWidth}px`;
      pill.style.height = `${selected.offsetHeight}px`;
      pill.style.opacity = "1";
    };
    place();
    const observer = new ResizeObserver(place);
    observer.observe(group);
    for (const child of group.children) if (child !== pill) observer.observe(child);
    return () => observer.disconnect();
  }, [value]);

  return <span ref={ref} className="glide-pill" aria-hidden />;
}
