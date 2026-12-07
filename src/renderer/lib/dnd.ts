// Drag and drop of entries: rows drag the entry id, folders, breadcrumbs, sidebar topics and the
// "Fragen" button accept it.
import { useEffect, useState, useSyncExternalStore } from "react";

export const ENTRY_MIME = "application/x-mp-entry";

/** Id of the entry being dragged. dragover cannot read the drag data, so targets that only accept some
 * entries (not the ones already inside) look here. */
let draggingEntry: string | null = null;
const dragListeners = new Set<() => void>();
const setDragging = (id: string | null) => {
  draggingEntry = id;
  for (const l of dragListeners) l();
};
/** Id of the entry being dragged right now (re-renders on start and end), e.g. to show drop areas only then. */
export function useDraggingEntry(): string | null {
  return useSyncExternalStore(
    (l) => (dragListeners.add(l), () => dragListeners.delete(l)),
    () => draggingEntry,
  );
}
export function beginEntryDrag(id: string): void {
  // Deferred: changing the DOM inside dragstart makes Chromium cancel the drag.
  draggingEntry = id;
  setTimeout(() => draggingEntry === id && setDragging(id));
  const end = () => {
    setDragging(null);
    window.removeEventListener("dragend", end, true);
    window.removeEventListener("drop", end, true);
    window.removeEventListener("mousemove", end, true);
  };
  window.addEventListener("dragend", end, true);
  // Deferred: let the drop handlers still see the id.
  window.addEventListener("drop", () => setTimeout(end), { capture: true, once: true });
  window.addEventListener("mousemove", end, true);
}

/** First non-transparent background behind `el`, so the ghost keeps the surface the row sits on. */
function surfaceBehind(el: HTMLElement): string {
  for (let n: HTMLElement | null = el; n; n = n.parentElement) {
    const bg = getComputedStyle(n).backgroundColor;
    if (bg && bg !== "transparent" && !/rgba?\(.*,\s*0\)$/.test(bg)) return bg;
  }
  return "var(--background)";
}

/** A transparent pixel: the native drag image. A big native drag bitmap (a whole wide row) makes Windows
 * drag with heavy lag, so the visible ghost is a DOM element instead (see setDragGhost). */
const EMPTY_DRAG_IMAGE = (() => {
  if (typeof Image === "undefined") return null;
  const img = new Image(1, 1);
  img.src = "data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7";
  return img;
})();

/** Widest the ghost gets: a full-width row from a 27" layout would cover the drop targets. */
const GHOST_MAX_W = 720;

let activeGhost: (() => void) | null = null;

/**
 * Drag ghost: a detailed copy of the dragged element (the row looks as it does in the list, lifted onto
 * a card) that follows the pointer. The copy is a fixed DOM layer moved with a transform from a
 * capture-phase dragover listener, which stays smooth; Chromium's own drag image is set to a
 * transparent pixel (its snapshot grabbed far more than the row, and large drag bitmaps lag on Windows).
 */
export function setDragGhost(e: React.DragEvent, source?: HTMLElement | null): void {
  activeGhost?.();
  const el = source ?? (e.currentTarget as HTMLElement);
  const rect = el.getBoundingClientRect();
  const cs = getComputedStyle(el);
  const width = Math.min(rect.width, GHOST_MAX_W);
  const clone = el.cloneNode(true) as HTMLElement;
  clone.removeAttribute("id");
  for (const n of clone.querySelectorAll("[id]")) n.removeAttribute("id");
  Object.assign(clone.style, { width: `${width}px`, margin: "0", boxShadow: "none" } satisfies Partial<CSSStyleDeclaration>);

  const surface = surfaceBehind(el);
  const wrap = document.createElement("div");
  Object.assign(wrap.style, {
    position: "fixed",
    top: "0",
    left: "0",
    width: `${width}px`,
    borderRadius: "10px",
    border: "1px solid var(--border)",
    // The surface may be translucent (cards over the canvas): lay it over the opaque canvas color.
    background: `linear-gradient(${surface}, ${surface}), var(--background)`,
    // The copy leaves its ancestors behind: carry over the text style it inherited from them.
    color: cs.color,
    fontFamily: cs.fontFamily,
    fontSize: cs.fontSize,
    lineHeight: cs.lineHeight,
    fontWeight: cs.fontWeight,
    boxShadow: "0 10px 28px rgb(0 0 0 / 0.18)",
    overflow: "hidden",
    opacity: "0.96",
    pointerEvents: "none",
    willChange: "transform",
    contain: "layout paint style",
    zIndex: "2147483647",
  } satisfies Partial<CSSStyleDeclaration>);
  wrap.appendChild(clone);

  const dx = Math.min(Math.max(e.clientX - rect.left, 0), width);
  const dy = Math.min(Math.max(e.clientY - rect.top, 0), rect.height);
  let x = e.clientX;
  let y = e.clientY;
  let frame = 0;
  const place = () => {
    frame = 0;
    wrap.style.transform = `translate3d(${x - dx}px, ${y - dy}px, 0)`;
  };
  place();
  document.body.appendChild(wrap);
  if (EMPTY_DRAG_IMAGE) e.dataTransfer.setDragImage(EMPTY_DRAG_IMAGE, 0, 0);

  const onOver = (ev: DragEvent) => {
    wrap.style.visibility = "";
    x = ev.clientX;
    y = ev.clientY;
    if (!frame) frame = requestAnimationFrame(place);
  };
  // Leaving the window: hide the ghost until the pointer comes back.
  const onLeave = (ev: DragEvent) => {
    if (!ev.relatedTarget) wrap.style.visibility = "hidden";
  };
  const cleanup = () => {
    if (frame) cancelAnimationFrame(frame);
    window.removeEventListener("dragover", onOver, true);
    window.removeEventListener("dragleave", onLeave, true);
    window.removeEventListener("dragend", cleanup, true);
    window.removeEventListener("drop", cleanup, true);
    window.removeEventListener("mousemove", cleanup, true);
    wrap.remove();
    if (activeGhost === cleanup) activeGhost = null;
  };
  // Capture phase: drop targets stop propagation of their dragover, the ghost must still follow.
  window.addEventListener("dragover", onOver, true);
  window.addEventListener("dragleave", onLeave, true);
  window.addEventListener("dragend", cleanup, true);
  window.addEventListener("drop", cleanup, true);
  // Fallback: when the dragged row unmounts mid-drag its dragend never reaches the window; mouse moves
  // only fire again once the drag is over.
  window.addEventListener("mousemove", cleanup, true);
  activeGhost = cleanup;
}

/**
 * Drop target for a dragged entry. `over` lights the target while an entry hovers it.
 * `accepts` filters entries (e.g. not the ones already in this folder); with `claim`, a refused entry
 * still stops here instead of falling through to an enclosing target.
 */
export function useEntryDrop(onDrop: (entryId: string) => void, opts: { accepts?: (entryId: string) => boolean; claim?: boolean } = {}) {
  const [over, setOver] = useState(false);
  // A nested target can take the drop (and stop it), so the outer one never sees its dragleave/drop.
  useEffect(() => {
    if (!over) return;
    const off = () => setOver(false);
    window.addEventListener("dragend", off, true);
    window.addEventListener("drop", off, true);
    return () => {
      window.removeEventListener("dragend", off, true);
      window.removeEventListener("drop", off, true);
    };
  }, [over]);
  const ok = () => !opts.accepts || !draggingEntry || opts.accepts(draggingEntry);
  return {
    over,
    props: {
      onDragOver: (e: React.DragEvent) => {
        if (!e.dataTransfer.types.includes(ENTRY_MIME)) return;
        if (!ok()) {
          if (opts.claim) e.stopPropagation();
          setOver(false);
          return;
        }
        e.preventDefault();
        e.stopPropagation();
        e.dataTransfer.dropEffect = "move";
        setOver(true);
      },
      onDragLeave: (e: React.DragEvent) => {
        // Moving onto a child element fires dragleave on the parent: only reset when really leaving.
        if (!(e.currentTarget as HTMLElement).contains(e.relatedTarget as Node | null)) setOver(false);
      },
      onDrop: (e: React.DragEvent) => {
        setOver(false);
        const id = e.dataTransfer.getData(ENTRY_MIME);
        if (!id) return;
        if (opts.accepts && !opts.accepts(id)) {
          if (opts.claim) e.stopPropagation();
          return;
        }
        e.preventDefault();
        e.stopPropagation();
        onDrop(id);
      },
    },
  };
}
