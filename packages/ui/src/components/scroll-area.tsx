import * as React from 'react';
import { ScrollArea as ScrollAreaPrimitive } from 'radix-ui';
import { cn } from '@atd/ui/lib/utils';
import { ScrollShadowDefaultContext } from '@atd/ui/lib/scroll-shadow-context';

type ScrollOrientation = 'vertical' | 'horizontal' | 'both';

/**
 * How a scroll area keeps its bars off the content. Each reserved lane is coupled in CSS
 * (`packages/ui/src/styles.css`) to `var(--scroll-bar-size)` + the active edge inset +
 * `var(--scroll-bar-gap)` (18px at default `barInset="inset"`, 14px at `barInset="flush"`), giving
 * the 7px thumb a 6px gap to the viewport edge regardless of bar inset overrides.
 * - `auto` (default): an axis reserves its lane while content overflows past `OVERFLOW_THRESHOLD_PX`,
 *   so areas that do not scroll keep their full width.
 * - `stable`: the lanes are always reserved, so content does not reflow when overflow starts;
 *   for scrollers whose content grows and shrinks while the user works.
 * - `none`: the content's own padding already clears the bars (for example full-bleed page,
 *   dialog, or popover scrollers whose bars float inside that padding); nothing is reserved.
 */
type ScrollGutter = 'auto' | 'stable' | 'none';

/**
 * Distance between the scrollbar track and the scroll root's outer edges (`--scroll-bar-inset`).
 * - `inset` (default): 4px track inset (5px to the visible 7px thumb), keeping bars clear of
 *   container borders and rounded corners.
 * - `flush`: 0px track inset (1px to the thumb), for scrollers whose parent already provides edge
 *   padding (such as `p-1` menus/selects/command lists or pre-inset page scrollers).
 */
type ScrollBarInset = 'inset' | 'flush';

function ScrollAreaRoot({
  className,
  barInset = 'inset',
  ...props
}: React.ComponentProps<typeof ScrollAreaPrimitive.Root> & {
  barInset?: ScrollBarInset;
}) {
  return (
    <ScrollAreaPrimitive.Root
      data-slot="scroll-area"
      data-bar-inset={barInset === 'flush' ? 'flush' : undefined}
      className={cn('relative flex min-h-0 min-w-0 flex-col overflow-hidden', className)}
      {...props}
    />
  );
}

/**
 * The scrolling surface. It owns the bar lanes (`gutter`), overflow reporting (`data-overflow-*`),
 * and the edge fade (`scrollShadow`), because all three follow its own overflow; `orientation`
 * names the axes that scroll and must match the bars rendered beside it. The lane is a margin
 * rather than padding: padding would scroll away with content that also overflows along the other
 * axis.
 */
function ScrollAreaViewport({
  className,
  ref,
  orientation = 'vertical',
  gutter = 'auto',
  scrollShadow,
  ...props
}: React.ComponentProps<typeof ScrollAreaPrimitive.Viewport> & {
  orientation?: ScrollOrientation;
  gutter?: ScrollGutter;
  /** Soft content fade at the scrolled edges; undefined inherits the host surface's default. */
  scrollShadow?: boolean | undefined;
}) {
  const node = React.useRef<HTMLDivElement | null>(null);
  const setRefs = React.useCallback(
    (element: HTMLDivElement | null) => {
      node.current = element;
      const cleanup = setRef(ref, element);
      // React 19 ref callbacks may own resources through their returned cleanup. Forwarding only
      // the node drops that cleanup, keeping observers of a removed viewport alive.
      return () => {
        node.current = null;
        if (typeof cleanup === 'function') cleanup();
        else setRef(ref, null);
      };
    },
    [ref],
  );
  const scrollsY = orientation !== 'horizontal';
  const scrollsX = orientation !== 'vertical';
  const defaultShadow = React.useContext(ScrollShadowDefaultContext);
  const shadows = (scrollShadow ?? defaultShadow) && scrollsY;
  const state = useViewportState(node, {
    edges: shadows,
    overflowY: scrollsY,
    overflowX: scrollsX,
  });
  const overflowY = scrollsY && has(state, OVERFLOW_Y);
  const overflowX = scrollsX && has(state, OVERFLOW_X);
  const laneY = scrollsY && (gutter === 'stable' || (gutter === 'auto' && overflowY));
  const laneX = scrollsX && (gutter === 'stable' || (gutter === 'auto' && overflowX));
  return (
    <ScrollAreaPrimitive.Viewport
      ref={setRefs}
      data-slot="scroll-area-viewport"
      className={cn(
        'min-h-0 min-w-0 flex-1 rounded-[inherit] transition-[color,box-shadow] outline-none focus-visible:ring-[3px] focus-visible:ring-ring/50 focus-visible:outline-1 [&>div]:block!',
        scrollsX && '[&>div]:table!',
        shadows && 'scroll-shadowed',
        className,
      )}
      {...props}
      data-lane-y={laneY || undefined}
      data-lane-x={laneX || undefined}
      data-overflow-y={scrollsY ? (overflowY ? 'true' : 'false') : undefined}
      data-overflow-x={scrollsX ? (overflowX ? 'true' : 'false') : undefined}
      data-top-scroll={(shadows && has(state, MORE_ABOVE)) || undefined}
      data-bottom-scroll={(shadows && has(state, MORE_BELOW)) || undefined}
    />
  );
}

function ScrollArea({
  children,
  viewportClassName,
  viewportRef,
  viewportProps,
  orientation = 'vertical',
  gutter = 'auto',
  barInset = 'inset',
  scrollShadow,
  ...props
}: React.ComponentProps<typeof ScrollAreaRoot> & {
  viewportClassName?: string;
  viewportRef?: React.Ref<HTMLDivElement>;
  viewportProps?: Omit<
    React.ComponentProps<typeof ScrollAreaViewport>,
    'children' | 'className' | 'ref' | 'orientation' | 'gutter' | 'scrollShadow'
  >;
  orientation?: ScrollOrientation;
  gutter?: ScrollGutter;
  /** Soft content fade at the scrolled edges revealing further content (vertical only). */
  scrollShadow?: boolean;
}) {
  return (
    <ScrollAreaRoot barInset={barInset} {...props}>
      <ScrollAreaViewport
        ref={viewportRef}
        orientation={orientation}
        gutter={gutter}
        scrollShadow={scrollShadow}
        className={viewportClassName}
        {...viewportProps}
      >
        {children}
      </ScrollAreaViewport>
      {orientation !== 'horizontal' && <ScrollBar />}
      {orientation !== 'vertical' && <ScrollBar orientation="horizontal" />}
      <ScrollAreaPrimitive.Corner />
    </ScrollAreaRoot>
  );
}

const SHADOW_EDGE_PX = 1;
const OVERFLOW_THRESHOLD_PX = 1;
const MORE_ABOVE = 1;
const MORE_BELOW = 2;
const OVERFLOW_Y = 4;
const OVERFLOW_X = 8;

function has(state: number, flag: number): boolean {
  return (state & flag) !== 0;
}

/** Assigns a forwarded ref without the caller touching props inline. */
function setRef(ref: React.Ref<HTMLDivElement> | undefined, node: HTMLDivElement | null) {
  if (typeof ref === 'function') {
    return ref(node);
  } else if (ref) {
    ref.current = node;
  }
}

interface ViewportWatch {
  /** Track whether content lies beyond the top and bottom edges. */
  edges: boolean;
  /** Track whether content overflows vertically / horizontally. */
  overflowY: boolean;
  overflowX: boolean;
}

/**
 * Overflow bits for a viewport. Requires >`OVERFLOW_THRESHOLD_PX` of scrollable distance so 1px
 * subpixel rounding neither reserves a lane nor exposes a phantom Radix bar (suppressed in CSS via
 * `data-overflow-*`).
 */
function readViewport(node: HTMLDivElement, watch: ViewportWatch): number {
  let state = 0;
  if (watch.edges || watch.overflowY) {
    const maxScrollY = node.scrollHeight - node.clientHeight;
    if (watch.edges && maxScrollY > SHADOW_EDGE_PX) {
      // Overscroll or a transient offset cannot reveal an edge when the content actually fits.
      if (node.scrollTop > SHADOW_EDGE_PX) state |= MORE_ABOVE;
      if (node.scrollTop < maxScrollY - SHADOW_EDGE_PX) state |= MORE_BELOW;
    }
    if (watch.overflowY && maxScrollY > OVERFLOW_THRESHOLD_PX) state |= OVERFLOW_Y;
  }
  if (watch.overflowX && node.scrollWidth - node.clientWidth > OVERFLOW_THRESHOLD_PX) {
    state |= OVERFLOW_X;
  }
  return state;
}

/**
 * Overflow bits for a viewport. Scrolls, viewport resizes and content resizes (Radix wraps the
 * children in one element) recompute them after layout, so render never reads layout; the state is
 * a small number, so unchanged reads bail out without rendering. Mirrors HeroUI's `useScrollShadow`
 * state model (`data-top-scroll` / `data-bottom-scroll`). A reserved lane narrows the content,
 * which can only make it taller, so toggling a lane settles in one pass.
 *
 * The watch starts in the layout phase, never in a passive effect: React runs passive effects after
 * the first paint for any commit outside a discrete event (content that arrives from a load), which
 * would paint that frame without its fade or lanes. Ancestors' layout effects may still move the
 * scroll position after this one reads (the transcript pins to its end); the scroll event and the
 * observer's first report both arrive before that frame paints, and re-read it. Bits for a watch
 * that is off may go stale, which is harmless: every consumer is gated by the same flag.
 */
function useViewportState(
  target: React.RefObject<HTMLDivElement | null>,
  { edges, overflowY, overflowX }: ViewportWatch,
): number {
  const [state, setState] = React.useState(0);
  React.useLayoutEffect(() => {
    const node = target.current;
    if (!node || !(edges || overflowY || overflowX)) return;
    const update = () => setState(readViewport(node, { edges, overflowY, overflowX }));
    update();
    if (edges) node.addEventListener('scroll', update, { passive: true });
    const observer = typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(update);
    observer?.observe(node);
    if (node.firstElementChild) observer?.observe(node.firstElementChild);
    return () => {
      node.removeEventListener('scroll', update);
      observer?.disconnect();
    };
  }, [target, edges, overflowY, overflowX]);
  return state;
}

function ScrollBar({
  className,
  orientation = 'vertical',
  ...props
}: React.ComponentProps<typeof ScrollAreaPrimitive.ScrollAreaScrollbar>) {
  return (
    <ScrollAreaPrimitive.ScrollAreaScrollbar
      data-slot="scroll-area-scrollbar"
      data-orientation={orientation}
      orientation={orientation}
      className={cn(
        'group/scrollbar flex touch-none p-px transition-colors select-none data-horizontal:flex-col data-horizontal:border-t data-horizontal:border-t-transparent data-vertical:border-l data-vertical:border-l-transparent',
        className,
      )}
      {...props}
    >
      <ScrollAreaPrimitive.ScrollAreaThumb
        data-slot="scroll-area-thumb"
        className="relative flex-1 rounded-full bg-(--ata-scroll-thumb) transition-colors group-hover/scrollbar:bg-muted-foreground/50 active:bg-muted-foreground/70"
      />
    </ScrollAreaPrimitive.ScrollAreaScrollbar>
  );
}

export {
  ScrollArea,
  ScrollAreaRoot,
  ScrollAreaViewport,
  ScrollBar,
  type ScrollBarInset,
  type ScrollGutter,
};
