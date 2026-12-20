'use client';

import * as React from 'react';
import { cn } from '@atd/ui/lib/utils';
import { ignoreComposingEscape } from '@atd/ui/lib/ime';
import {
  isTriggerUnavailable,
  setForwardedRef,
  TooltipDelayContext,
  TooltipInstanceContext,
  useTooltipSession,
} from '@atd/ui/lib/tooltip';
import { Tooltip as TooltipPrimitive } from 'radix-ui';

function TooltipProvider({
  delayDuration = 0,
  ...props
}: React.ComponentProps<typeof TooltipPrimitive.Provider>) {
  return (
    <TooltipDelayContext value={delayDuration}>
      <TooltipPrimitive.Provider
        data-slot="tooltip-provider"
        delayDuration={delayDuration}
        {...props}
      />
    </TooltipDelayContext>
  );
}

function Tooltip({
  open,
  defaultOpen = false,
  onOpenChange,
  disabled = false,
  pinned = false,
  dismissOnClick = true,
  ...props
}: React.ComponentProps<typeof TooltipPrimitive.Root> & {
  /** Suppresses the tooltip and closes any open or pending state when true. */
  disabled?: boolean | undefined;
  /** Holds the tooltip open while true (unless disabled or hidden); normal dismissal resumes once cleared. */
  pinned?: boolean | undefined;
  /** Whether pressing the trigger closes the tooltip. Defaults to true. */
  dismissOnClick?: boolean | undefined;
}) {
  const { shown, instance, handleRadixOpenChange } = useTooltipSession({
    open,
    defaultOpen,
    onOpenChange,
    delayDuration: props.delayDuration,
    disabled,
    pinned,
    dismissOnClick,
  });

  return (
    <TooltipInstanceContext value={instance}>
      <TooltipPrimitive.Root
        data-slot="tooltip"
        {...props}
        open={shown}
        onOpenChange={handleRadixOpenChange}
        disableHoverableContent
      />
    </TooltipInstanceContext>
  );
}

function TooltipTrigger({
  ref,
  onFocus,
  onBlur,
  onPointerEnter,
  onPointerMove,
  onPointerLeave,
  onPointerDown,
  onClick,
  ...props
}: React.ComponentProps<typeof TooltipPrimitive.Trigger>) {
  const instance = React.useContext(TooltipInstanceContext);
  const setTrigger = instance?.setTrigger;
  const setRefs = React.useCallback(
    (element: HTMLButtonElement | null) => {
      setTrigger?.(element);
      const cleanup = setForwardedRef(ref, element);
      return () => {
        setTrigger?.(null);
        if (typeof cleanup === 'function') cleanup();
        else setForwardedRef(ref, null);
      };
    },
    [ref, setTrigger],
  );

  return (
    <TooltipPrimitive.Trigger
      ref={setRefs}
      data-slot="tooltip-trigger"
      onPointerEnter={(event) => {
        onPointerEnter?.(event);
        if (event.pointerType === 'touch') return;
        instance?.onPointerEnter(event.currentTarget);
      }}
      onPointerMove={(event) => {
        onPointerMove?.(event);
        if (event.pointerType === 'touch') return;
        instance?.onPointerMove(event.currentTarget);
      }}
      onPointerLeave={(event) => {
        onPointerLeave?.(event);
        instance?.onPointerLeave();
      }}
      onPointerDown={(event) => {
        onPointerDown?.(event);
        instance?.onPointerDown();
      }}
      onClick={(event) => {
        onClick?.(event);
        instance?.onClick();
      }}
      onFocus={(event) => {
        onFocus?.(event);
        if (
          !event.target.matches(':focus-visible') ||
          instance?.disabled ||
          isTriggerUnavailable(event.currentTarget)
        ) {
          event.preventDefault();
          return;
        }
        instance?.onFocus(event.currentTarget);
      }}
      onBlur={(event) => {
        onBlur?.(event);
        if (event.defaultPrevented) return;
        instance?.onBlur();
      }}
      {...props}
    />
  );
}

function TooltipContent({
  className,
  sideOffset = 0,
  collisionPadding = 8,
  children,
  onEscapeKeyDown,
  ...props
}: React.ComponentProps<typeof TooltipPrimitive.Content>) {
  return (
    <TooltipPrimitive.Portal>
      <TooltipPrimitive.Content
        data-slot="tooltip-content"
        sideOffset={sideOffset}
        collisionPadding={collisionPadding}
        className={cn(
          'z-50 inline-flex w-fit max-w-xs origin-(--radix-tooltip-content-transform-origin) items-center gap-1.5 rounded-xl bg-foreground px-3 py-1.5 text-xs text-background has-data-[slot=kbd]:pr-1.5 data-[side=bottom]:slide-in-from-top-2 data-[side=left]:slide-in-from-right-2 data-[side=right]:slide-in-from-left-2 data-[side=top]:slide-in-from-bottom-2 **:data-[slot=kbd]:relative **:data-[slot=kbd]:isolate **:data-[slot=kbd]:z-50 **:data-[slot=kbd]:rounded-lg data-[state=delayed-open]:animate-in data-[state=delayed-open]:fade-in-0 data-[state=delayed-open]:zoom-in-95 data-open:animate-in data-open:fade-in-0 data-open:zoom-in-95 data-closed:animate-out data-closed:fade-out-0 data-closed:zoom-out-95',
          className,
          'pointer-events-none max-w-[min(20rem,calc(100vw-16px))] wrap-anywhere select-none',
        )}
        {...props}
        onEscapeKeyDown={ignoreComposingEscape(onEscapeKeyDown)}
      >
        {children}
        <TooltipPrimitive.Arrow asChild>
          <span className="relative block h-[7px] w-[14px] overflow-hidden">
            <span className="absolute top-[-5px] left-[2px] size-2.5 rotate-45 rounded-[2px] bg-foreground" />
          </span>
        </TooltipPrimitive.Arrow>
      </TooltipPrimitive.Content>
    </TooltipPrimitive.Portal>
  );
}

export { Tooltip, TooltipContent, TooltipProvider, TooltipTrigger };
