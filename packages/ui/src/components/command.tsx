import * as React from 'react';
import { Command as CommandPrimitive } from 'cmdk';
import { isComposingKey } from '@atd/ui/lib/ime';
import { createPointerGate, type PointerGate } from '@atd/ui/lib/pointer-gate';
import { cn } from '@atd/ui/lib/utils';

import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@atd/ui/components/dialog';
import { InputGroup, InputGroupAddon } from '@atd/ui/components/input-group';
import { SearchIcon, CheckIcon } from 'lucide-react';
import { ScrollArea, type ScrollBarInset, type ScrollGutter } from '@atd/ui/components/scroll-area';

function isCommandNavKey(event: React.KeyboardEvent<HTMLDivElement>): boolean {
  return (
    event.key === 'ArrowDown' ||
    event.key === 'ArrowUp' ||
    event.key === 'Home' ||
    event.key === 'End' ||
    (event.ctrlKey && ['n', 'p', 'j', 'k'].includes(event.key))
  );
}

function Command({
  className,
  loop = true,
  pointerGate,
  onKeyDownCapture,
  onPointerMoveCapture,
  ...props
}: React.ComponentProps<typeof CommandPrimitive> & {
  pointerGate?: PointerGate | undefined;
}) {
  const [internalPointerGate] = React.useState(() => createPointerGate(true));
  const gate = pointerGate ?? internalPointerGate;

  return (
    <CommandPrimitive
      data-slot="command"
      loop={loop}
      className={cn(
        'flex size-full flex-col overflow-hidden rounded-3xl bg-popover p-1 text-popover-foreground',
        className,
      )}
      {...props}
      onKeyDownCapture={(event) => {
        onKeyDownCapture?.(event);
        if (!isComposingKey(event) && isCommandNavKey(event)) {
          gate.lock();
        }
      }}
      onPointerMoveCapture={(event) => {
        onPointerMoveCapture?.(event);
        if (!gate.allowMove(event)) {
          event.stopPropagation();
        }
      }}
    />
  );
}

function CommandDialog({
  title = 'Command Palette',
  description = 'Search for a command to run...',
  children,
  className,
  showCloseButton = false,
  ...props
}: React.ComponentProps<typeof Dialog> & {
  title?: string;
  description?: string;
  className?: string;
  showCloseButton?: boolean;
}) {
  return (
    <Dialog {...props}>
      <DialogHeader className="sr-only">
        <DialogTitle>{title}</DialogTitle>
        <DialogDescription>{description}</DialogDescription>
      </DialogHeader>
      <DialogContent
        className={cn('top-1/3 translate-y-0 overflow-hidden rounded-3xl! p-0', className)}
        showCloseButton={showCloseButton}
      >
        {children}
      </DialogContent>
    </Dialog>
  );
}

function CommandInput({
  className,
  action,
  ...props
}: React.ComponentProps<typeof CommandPrimitive.Input> & {
  /** Optional trailing control rendered inside the field, opposite the search icon. */
  action?: React.ReactNode;
}) {
  return (
    <div data-slot="command-input-wrapper" className="p-1">
      <InputGroup className="h-8! bg-input/50">
        <CommandPrimitive.Input
          data-slot="command-input"
          className={cn(
            'w-full text-sm outline-hidden disabled:cursor-not-allowed disabled:opacity-50',
            className,
          )}
          {...props}
        />
        {action && (
          <InputGroupAddon align="inline-end" className="py-0">
            {action}
          </InputGroupAddon>
        )}
        <InputGroupAddon>
          <SearchIcon className="size-4 shrink-0 opacity-50" />
        </InputGroupAddon>
      </InputGroup>
    </div>
  );
}

function CommandList({
  className,
  gutter = 'auto',
  barInset = 'flush',
  scrollShadow = false,
  children,
  ...props
}: React.ComponentProps<typeof CommandPrimitive.List> & {
  gutter?: ScrollGutter;
  barInset?: ScrollBarInset;
  /** The scroll area's soft content fade at the scrolled edges (`.scroll-shadowed`). */
  scrollShadow?: boolean;
}) {
  return (
    <ScrollArea
      className={cn('min-h-0 max-h-72', className)}
      viewportClassName="max-h-[inherit]"
      gutter={gutter}
      barInset={barInset}
      scrollShadow={scrollShadow}
    >
      <CommandPrimitive.List
        data-slot="command-list"
        className="scroll-py-1 outline-none"
        {...props}
      >
        {children}
      </CommandPrimitive.List>
    </ScrollArea>
  );
}

function CommandEmpty({
  className,
  ...props
}: React.ComponentProps<typeof CommandPrimitive.Empty>) {
  return (
    <CommandPrimitive.Empty
      data-slot="command-empty"
      className={cn('py-6 text-center text-sm', className)}
      {...props}
    />
  );
}

function CommandGroup({
  className,
  ...props
}: React.ComponentProps<typeof CommandPrimitive.Group>) {
  return (
    <CommandPrimitive.Group
      data-slot="command-group"
      className={cn(
        'overflow-hidden p-1 text-foreground **:[[cmdk-group-heading]]:px-2 **:[[cmdk-group-heading]]:py-1.5 **:[[cmdk-group-heading]]:text-xs **:[[cmdk-group-heading]]:font-medium **:[[cmdk-group-heading]]:text-muted-foreground',
        className,
      )}
      {...props}
    />
  );
}

function CommandSeparator({
  className,
  ...props
}: React.ComponentProps<typeof CommandPrimitive.Separator>) {
  return (
    <CommandPrimitive.Separator
      data-slot="command-separator"
      className={cn('my-1 h-px bg-border/50', className)}
      {...props}
    />
  );
}

function CommandItem({
  className,
  children,
  ...props
}: React.ComponentProps<typeof CommandPrimitive.Item>) {
  return (
    <CommandPrimitive.Item
      data-slot="command-item"
      className={cn(
        "group/command-item relative flex min-h-7 cursor-pointer items-center gap-2 rounded-xl px-2 py-1.5 text-sm outline-hidden select-none in-data-[slot=dialog-content]:rounded-2xl data-[disabled=true]:pointer-events-none data-[disabled=true]:opacity-50 data-selected:bg-accent data-selected:text-foreground [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4 data-selected:*:[svg]:text-foreground",
        className,
      )}
      {...props}
    >
      {children}
      <CheckIcon className="ml-auto opacity-0 group-has-data-[slot=command-shortcut]/command-item:hidden group-data-[checked=true]/command-item:opacity-100" />
    </CommandPrimitive.Item>
  );
}

function CommandShortcut({ className, ...props }: React.ComponentProps<'span'>) {
  return (
    <span
      data-slot="command-shortcut"
      className={cn(
        'ml-auto text-xs tracking-widest text-muted-foreground group-data-selected/command-item:text-foreground',
        className,
      )}
      {...props}
    />
  );
}

export {
  Command,
  CommandDialog,
  CommandInput,
  CommandList,
  CommandEmpty,
  CommandGroup,
  CommandItem,
  CommandShortcut,
  CommandSeparator,
};
