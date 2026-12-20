import * as React from 'react';

/** Matches Radix Tooltip's global open broadcast so fallback opens still close other tooltips. */
const TOOLTIP_OPEN_EVENT = 'tooltip.open';

export const TooltipDelayContext = React.createContext(0);

export interface TooltipInstance {
  disabled: boolean;
  setTrigger: (element: HTMLElement | null) => void;
  onPointerEnter: (trigger: HTMLElement) => void;
  onPointerMove: (trigger: HTMLElement) => void;
  onPointerLeave: () => void;
  onPointerDown: () => void;
  onClick: () => void;
  onFocus: (trigger: HTMLElement) => void;
  onBlur: () => void;
}

export const TooltipInstanceContext = React.createContext<TooltipInstance | null>(null);

/**
 * Whether `trigger` cannot currently own a tooltip because it, an ancestor, or the window was
 * programmatically hidden or disabled. Intentionally ignores `opacity` (hover-revealed bars keep
 * keyboard focus) and `aria-disabled` (locked controls that explain why in a tooltip).
 */
export function isTriggerUnavailable(trigger: HTMLElement): boolean {
  if (!trigger.isConnected) return true;
  if (document.hidden || document.documentElement.dataset.windowVisible === 'false') return true;
  if (trigger.matches(':disabled') || trigger.closest('[inert], [hidden]') !== null) return true;
  const { visibility } = getComputedStyle(trigger);
  if (visibility === 'hidden' || visibility === 'collapse') return true;
  for (let node: HTMLElement | null = trigger; node; node = node.parentElement) {
    if (getComputedStyle(node).display === 'none') return true;
  }
  return false;
}

/** Assigns a forwarded ref without touching `ref.current` during render. */
export function setForwardedRef<T>(
  ref: React.Ref<T> | undefined,
  node: T | null,
): void | (() => void) {
  if (typeof ref === 'function') return ref(node);
  if (ref) ref.current = node;
}

export interface TooltipSessionOptions {
  open: boolean | undefined;
  defaultOpen: boolean;
  onOpenChange: ((open: boolean) => void) | undefined;
  delayDuration: number | undefined;
  disabled: boolean;
  pinned: boolean;
  dismissOnClick: boolean;
}

/**
 * Owns a tooltip's open/hover/focus session so programmatic hiding (`disabled`, `:disabled`,
 * `[inert]`, `[hidden]`, `display: none`, `visibility: hidden`, or hidden window) closes the
 * tooltip immediately, clears stale hover/delay state, and prevents phantom re-opens on return.
 */
export function useTooltipSession({
  open: openProp,
  defaultOpen,
  onOpenChange,
  delayDuration,
  disabled,
  pinned,
  dismissOnClick,
}: TooltipSessionOptions) {
  const providerDelay = React.useContext(TooltipDelayContext);
  const effectiveDelay = delayDuration ?? providerDelay;
  const [uncontrolledOpen, setUncontrolledOpen] = React.useState(defaultOpen);
  const isControlled = openProp !== undefined;
  const rawOpen = isControlled ? openProp : uncontrolledOpen;

  const [trigger, setTriggerNode] = React.useState<HTMLElement | null>(null);
  const [watching, setWatching] = React.useState(false);
  const [suppressed, setSuppressed] = React.useState(false);

  const [wasDisabled, setWasDisabled] = React.useState(disabled);
  if (wasDisabled !== disabled) {
    setWasDisabled(disabled);
    if (disabled) {
      if (!isControlled) setUncontrolledOpen(false);
      setWatching(false);
      setSuppressed(false);
    }
  }

  const hoverRef = React.useRef(false);
  const focusRef = React.useRef(false);
  const pressKeepRef = React.useRef(false);
  // Programmatic hides (inert, disabled, hidden window) skip pointerleave, leaving Radix's own
  // `hasPointerMoveOpenedRef` stuck true; a fallback timer handles the first hover after recovery.
  const staleRadixHoverRef = React.useRef(false);
  const fallbackTimerRef = React.useRef(0);

  const clearFallbackTimer = () => {
    if (fallbackTimerRef.current) {
      window.clearTimeout(fallbackTimerRef.current);
      fallbackTimerRef.current = 0;
    }
  };

  const commitOpen = (next: boolean) => {
    if (!isControlled) setUncontrolledOpen(next);
    if (next !== rawOpen) onOpenChange?.(next);
  };

  const latestRef = React.useRef({ disabled, commitOpen });
  React.useLayoutEffect(() => {
    latestRef.current = { disabled, commitOpen };
  });

  const resetSessionRefs = React.useEffectEvent(() => {
    const wasHovered = hoverRef.current;
    hoverRef.current = false;
    focusRef.current = false;
    pressKeepRef.current = false;
    if (wasHovered) staleRadixHoverRef.current = true;
    clearFallbackTimer();
    if (rawOpen) onOpenChange?.(false);
  });

  const forceClose = React.useEffectEvent(() => {
    resetSessionRefs();
    setWatching(false);
    if (!isControlled) setUncontrolledOpen(false);
  });

  React.useEffect(() => () => clearFallbackTimer(), []);

  React.useEffect(() => {
    if (!disabled) return;
    resetSessionRefs();
  }, [disabled]);

  const setTrigger = React.useCallback((node: HTMLElement | null) => {
    setTriggerNode(node);
    if (!node) setSuppressed(false);
  }, []);

  const active = watching || rawOpen || pinned || suppressed;
  React.useEffect(() => {
    if (disabled || !active || !trigger) return;
    const sync = () => {
      const unavailable = isTriggerUnavailable(trigger);
      setSuppressed(unavailable);
      if (unavailable) forceClose();
    };
    sync();
    const observer = new MutationObserver(sync);
    for (let node: HTMLElement | null = trigger; node; node = node.parentElement) {
      observer.observe(node, { attributes: true });
    }
    document.addEventListener('visibilitychange', sync);
    return () => {
      observer.disconnect();
      document.removeEventListener('visibilitychange', sync);
    };
  }, [active, disabled, trigger]);

  const shown = !disabled && !(trigger !== null && suppressed) && (pinned || rawOpen);

  function handleRadixOpenChange(next: boolean) {
    if (next) {
      if (disabled || (trigger !== null && isTriggerUnavailable(trigger))) return;
      if (!hoverRef.current && !focusRef.current) return;
      clearFallbackTimer();
      commitOpen(true);
      return;
    }
    if (!dismissOnClick) {
      if (hoverRef.current && !disabled && (trigger === null || !isTriggerUnavailable(trigger))) {
        return;
      }
      if (pressKeepRef.current) return;
    }
    commitOpen(false);
  }

  function keepOnPress() {
    pressKeepRef.current = true;
    queueMicrotask(() => {
      pressKeepRef.current = false;
    });
  }

  const instance: TooltipInstance = {
    disabled,
    setTrigger,
    onPointerEnter(element) {
      if (disabled || isTriggerUnavailable(element)) return;
      hoverRef.current = true;
      setSuppressed(false);
      setWatching(true);
    },
    onPointerMove(element) {
      if (disabled || isTriggerUnavailable(element)) {
        hoverRef.current = false;
        return;
      }
      if (!hoverRef.current) {
        hoverRef.current = true;
        setSuppressed(false);
        setWatching(true);
      }
      if (staleRadixHoverRef.current) {
        staleRadixHoverRef.current = false;
        clearFallbackTimer();
        fallbackTimerRef.current = window.setTimeout(() => {
          fallbackTimerRef.current = 0;
          const latest = latestRef.current;
          if (!hoverRef.current || latest.disabled || isTriggerUnavailable(element)) return;
          document.dispatchEvent(new CustomEvent(TOOLTIP_OPEN_EVENT));
          latest.commitOpen(true);
        }, effectiveDelay);
      }
    },
    onPointerLeave() {
      hoverRef.current = false;
      staleRadixHoverRef.current = false;
      clearFallbackTimer();
      if (!focusRef.current) setWatching(false);
      commitOpen(false);
    },
    onPointerDown() {
      clearFallbackTimer();
      if (!dismissOnClick) keepOnPress();
    },
    onClick() {
      if (dismissOnClick) clearFallbackTimer();
      else keepOnPress();
    },
    onFocus(element) {
      if (disabled || isTriggerUnavailable(element)) return;
      focusRef.current = true;
      setSuppressed(false);
      setWatching(true);
    },
    onBlur() {
      clearFallbackTimer();
      focusRef.current = false;
      if (!hoverRef.current) setWatching(false);
    },
  };

  return { shown, instance, handleRadixOpenChange };
}
