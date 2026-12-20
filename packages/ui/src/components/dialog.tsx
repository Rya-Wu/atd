'use client';

import * as React from 'react';
import { cn } from '@atd/ui/lib/utils';
import { ignoreComposingEscape } from '@atd/ui/lib/ime';
import { Dialog as DialogPrimitive } from 'radix-ui';

import { Button } from '@atd/ui/components/button';
import { XIcon } from 'lucide-react';

function Dialog({ ...props }: React.ComponentProps<typeof DialogPrimitive.Root>) {
  return <DialogPrimitive.Root data-slot="dialog" {...props} />;
}

function DialogTrigger({ ...props }: React.ComponentProps<typeof DialogPrimitive.Trigger>) {
  return <DialogPrimitive.Trigger data-slot="dialog-trigger" {...props} />;
}

function DialogPortal({ ...props }: React.ComponentProps<typeof DialogPrimitive.Portal>) {
  return <DialogPrimitive.Portal data-slot="dialog-portal" {...props} />;
}

function DialogClose({ ...props }: React.ComponentProps<typeof DialogPrimitive.Close>) {
  return <DialogPrimitive.Close data-slot="dialog-close" {...props} />;
}

function DialogOverlay({
  className,
  ...props
}: React.ComponentProps<typeof DialogPrimitive.Overlay>) {
  return (
    <DialogPrimitive.Overlay
      data-slot="dialog-overlay"
      className={cn(
        'fixed inset-0 isolate z-50 bg-black/30 duration-100 supports-backdrop-filter:backdrop-blur-sm data-open:animate-in data-open:fade-in-0 data-closed:animate-out data-closed:fade-out-0 [:root[data-window-visible=false]_&]:data-closed:animate-none',
        className,
      )}
      {...props}
    />
  );
}

/**
 * The dialog surface. `material` defaults to `backdrop` so the glass sits on a childless layer
 * behind the content (`glass-host`) instead of hosting interactive controls, scrollbars, and
 * changing footer labels inside WebKit's `WKMaterialHostingSupport` view (`surface` remains
 * available for static childless surfaces).
 */
function DialogContent({
  className,
  children,
  showCloseButton = true,
  overlayClassName,
  material = 'backdrop',
  onEscapeKeyDown,
  ...props
}: React.ComponentProps<typeof DialogPrimitive.Content> & {
  showCloseButton?: boolean;
  overlayClassName?: string;
  material?: 'surface' | 'backdrop';
}) {
  return (
    <DialogPortal>
      <DialogOverlay className={overlayClassName} />
      <DialogPrimitive.Content
        data-slot="dialog-content"
        data-has-close={showCloseButton}
        className={cn(
          'group/dialog-content fixed top-1/2 left-1/2 z-50 grid max-h-[calc(100dvh-2rem)] w-[calc(100%-2rem)] max-w-md -translate-x-1/2 -translate-y-1/2 gap-6 overflow-hidden rounded-[min(var(--radius-4xl),24px)] p-6 text-sm text-popover-foreground duration-100 outline-none data-open:animate-in data-open:fade-in-0 data-open:zoom-in-95 data-closed:animate-out data-closed:fade-out-0 data-closed:zoom-out-95 [:root[data-window-visible=false]_&]:data-closed:animate-none',
          material === 'surface' ? 'surface-glass' : 'glass-host',
          className,
        )}
        {...props}
        onEscapeKeyDown={ignoreComposingEscape(onEscapeKeyDown)}
      >
        {material === 'backdrop' && (
          <span
            aria-hidden
            data-slot="dialog-backdrop"
            className="pointer-events-none absolute inset-0 z-0 rounded-[inherit] surface-glass"
          />
        )}
        {children}
        {showCloseButton && (
          <DialogPrimitive.Close data-slot="dialog-close" asChild>
            <Button variant="secondary" className="absolute top-4 right-4" size="icon-sm">
              <XIcon />
              <span className="sr-only">Close</span>
            </Button>
          </DialogPrimitive.Close>
        )}
      </DialogPrimitive.Content>
    </DialogPortal>
  );
}

function DialogHeader({ className, ...props }: React.ComponentProps<'div'>) {
  return (
    <div
      data-slot="dialog-header"
      className={cn(
        'flex min-w-0 shrink-0 flex-col gap-1.5 group-data-[has-close=true]/dialog-content:pr-7',
        className,
      )}
      {...props}
    />
  );
}

/**
 * The dialog's actions, trailing on one line at every width a desktop window takes, as the alert
 * dialog's are: never stacked by the viewport. A footer that may run short of room keeps itself on
 * one line by compacting its secondary actions (the renderer's `useOneLineActions`).
 */
function DialogFooter({
  className,
  showCloseButton = false,
  children,
  ...props
}: React.ComponentProps<'div'> & {
  showCloseButton?: boolean;
}) {
  return (
    <div data-slot="dialog-footer" className={cn('flex justify-end gap-2', className)} {...props}>
      {children}
      {showCloseButton && (
        <DialogPrimitive.Close asChild>
          <Button variant="outline">Close</Button>
        </DialogPrimitive.Close>
      )}
    </div>
  );
}

function DialogTitle({
  className,
  children,
  ...props
}: React.ComponentProps<typeof DialogPrimitive.Title>) {
  return (
    <DialogPrimitive.Title
      data-slot="dialog-title"
      title={typeof children === 'string' ? children : undefined}
      className={cn('min-w-0 truncate font-heading text-base leading-none font-medium', className)}
      {...props}
    >
      {children}
    </DialogPrimitive.Title>
  );
}

function DialogDescription({
  className,
  children,
  ...props
}: React.ComponentProps<typeof DialogPrimitive.Description>) {
  return (
    <DialogPrimitive.Description
      data-slot="dialog-description"
      title={typeof children === 'string' ? children : undefined}
      className={cn(
        'min-w-0 truncate text-sm text-muted-foreground *:[a]:underline *:[a]:underline-offset-3 *:[a]:hover:text-foreground',
        className,
      )}
      {...props}
    >
      {children}
    </DialogPrimitive.Description>
  );
}

export {
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogOverlay,
  DialogPortal,
  DialogTitle,
  DialogTrigger,
};
