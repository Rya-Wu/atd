import * as React from 'react';
import { cva, type VariantProps } from 'class-variance-authority';
import { cn } from '@atd/ui/lib/utils';
import { Slot } from 'radix-ui';

const badgeVariants = cva(
  'group/badge inline-flex h-5 w-fit shrink-0 items-center justify-center gap-1 overflow-hidden rounded-2xl border border-transparent px-2 py-0.5 text-xs font-medium whitespace-nowrap transition-all focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 has-data-[icon=inline-end]:pr-1.5 has-data-[icon=inline-start]:pl-1.5 aria-invalid:border-destructive aria-invalid:ring-destructive/20 dark:aria-invalid:ring-destructive/40 [&>svg]:pointer-events-none [&>svg]:size-3!',
  {
    variants: {
      variant: {
        default: 'bg-primary text-primary-foreground [a]:hover:bg-primary/80',
        secondary:
          'bg-(--ata-surface-raised-wash) text-secondary-foreground [a]:hover:bg-(--ata-material-selected)',
        destructive:
          'bg-destructive/10 text-destructive focus-visible:ring-destructive/20 dark:bg-destructive/20 dark:focus-visible:ring-destructive/40 [a]:hover:bg-destructive/20',
        outline:
          'border-border text-foreground [a]:hover:bg-(--ata-surface-ghost-hover) [a]:hover:text-muted-foreground',
        ghost: 'hover:bg-(--ata-surface-ghost-hover) hover:text-muted-foreground',
        link: 'text-primary underline-offset-4 hover:underline',
        // A status word in its tone's color on the tone's tint, like `destructive`; `tone` picks it.
        status: '',
      },
      tone: { amber: '', blue: '', green: '', red: '', gray: '' },
    },
    compoundVariants: [
      {
        variant: 'status',
        tone: 'amber',
        className: 'bg-status-amber/10 text-status-amber dark:bg-status-amber/20',
      },
      {
        variant: 'status',
        tone: 'blue',
        className: 'bg-status-blue/10 text-status-blue dark:bg-status-blue/20',
      },
      {
        variant: 'status',
        tone: 'green',
        className: 'bg-status-green/10 text-status-green dark:bg-status-green/20',
      },
      {
        variant: 'status',
        tone: 'red',
        className: 'bg-status-red/10 text-status-red dark:bg-status-red/20',
      },
      {
        variant: 'status',
        tone: 'gray',
        className: 'bg-muted-foreground/10 text-muted-foreground dark:bg-muted-foreground/20',
      },
    ],
    defaultVariants: {
      variant: 'default',
    },
  },
);

/** `tone` colors only the `status` variant: what the status asks of the reader, not its word. */
function Badge({
  className,
  variant = 'default',
  tone,
  asChild = false,
  ...props
}: React.ComponentProps<'span'> & VariantProps<typeof badgeVariants> & { asChild?: boolean }) {
  const Comp = asChild ? Slot.Root : 'span';

  return (
    <Comp
      data-slot="badge"
      data-variant={variant}
      data-tone={tone ?? undefined}
      className={cn(badgeVariants({ variant, tone }), className)}
      {...props}
    />
  );
}

export { Badge };
