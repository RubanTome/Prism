import type { Attachment } from "svelte/attachments";

interface Options {
  /** Width of the curved edge, in pixels. */
  bezel?: number;
  /** How far the edge bends what is behind it, in pixels. */
  strength?: number;
  /** Frosting of the backdrop, in pixels. */
  blur?: number;
}

export interface Slab extends Required<Options> {
  element: HTMLElement;
}

/** The slabs on the screen. The room draws what is seen through them. */
export const slabs = new Set<Slab>();
const watchers = new Set<() => void>();

/** Calls back when a slab appears, leaves, moves or changes size. */
export function onSlabsChanged(handler: () => void) {
  watchers.add(handler);
  return () => void watchers.delete(handler);
}

/**
 * Turns an element into a slab of glass: its rounded edge bends the backdrop,
 * and bends red, green and blue by different amounts, as a real prism does.
 *
 * The browser could do it with a backdrop filter, but it would then filter
 * every slab again for each picture: that cost more than the whole 3D scene.
 */
export function glass({ bezel = 22, strength = 46, blur = 6 }: Options = {}): Attachment<HTMLElement> {
  return (element) => {
    const slab = { element, bezel, strength, blur };
    const changed = () => watchers.forEach((tell) => tell());
    slabs.add(slab);
    const observer = new ResizeObserver(changed);
    observer.observe(element);
    // A slab only moves when what comes before it changes size.
    if (element.previousElementSibling) observer.observe(element.previousElementSibling);
    return () => {
      observer.disconnect();
      slabs.delete(slab);
      changed();
    };
  };
}
