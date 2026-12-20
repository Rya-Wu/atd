import * as React from 'react';
import { cva, type VariantProps } from 'class-variance-authority';
import { cn } from '@atd/ui/lib/utils';
import { Slot } from 'radix-ui';

const buttonVariants = cva(
  "group/button inline-flex shrink-0 items-center justify-center rounded-2xl border border-transparent bg-clip-padding text-sm font-medium whitespace-nowrap transition-[color,background-color,border-color,box-shadow] outline-none select-none disabled:pointer-events-none disabled:opacity-50 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4",
  {
    variants: {
      variant: {
        default: 'bg-primary text-primary-foreground hover:bg-primary/80',
        outline:
          'border-border bg-transparent hover:bg-(--ata-surface-ghost-hover) hover:text-foreground aria-expanded:bg-(--ata-material-selected) aria-expanded:text-foreground dark:hover:bg-input/30',
        secondary:
          'bg-(--ata-surface-raised-wash) text-secondary-foreground hover:bg-(--ata-material-selected) aria-expanded:bg-(--ata-material-selected) aria-expanded:text-secondary-foreground',
        ghost:
          'hover:bg-(--ata-surface-ghost-hover) hover:text-foreground aria-expanded:bg-(--ata-material-selected) aria-expanded:text-foreground aria-pressed:bg-(--ata-material-selected) aria-pressed:text-foreground dark:aria-expanded:bg-input dark:aria-pressed:bg-input',
        destructive:
          'bg-destructive/10 text-destructive hover:bg-destructive/20 focus-visible:border-destructive/40 focus-visible:ring-destructive/20 dark:bg-destructive/20 dark:hover:bg-destructive/30 dark:focus-visible:ring-destructive/40',
        link: 'text-primary underline-offset-4 hover:underline',
        // Glass controls (`glass-control` and `glass-state` in the shared styles): a control with
        // its own glass, or one flush inside another glass surface. Their states stay inside the
        // border box, since any outset shadow or ring would grow the glass layer. `glass` has no
        // border: the glass edge is an inset line, which a border would push 1px in from the edge
        // of the material, leaving a second ring outside it. `glass-ghost` has no material and
        // keeps the base transparent border, so its state layer fills the padding box and covers
        // the same area as a `ghost` button's hover fill.
        glass: 'border-0 surface-glass glass-control glass-state text-foreground',
        'glass-ghost': 'glass-state text-foreground',
      },
      size: {
        default:
          'h-8 gap-1.5 px-3 has-data-[icon=inline-end]:pr-2.5 has-data-[icon=inline-start]:pl-2.5',
        xs: "h-6 gap-1 px-2.5 text-xs has-data-[icon=inline-end]:pr-2 has-data-[icon=inline-start]:pl-2 [&_svg:not([class*='size-'])]:size-3",
        sm: 'h-7 gap-1 px-3 has-data-[icon=inline-end]:pr-2 has-data-[icon=inline-start]:pl-2',
        lg: 'h-9 gap-1.5 px-4 has-data-[icon=inline-end]:pr-3 has-data-[icon=inline-start]:pl-3',
        icon: 'size-8',
        'icon-xs': "size-6 [&_svg:not([class*='size-'])]:size-3",
        'icon-sm': 'size-7',
        'icon-lg': 'size-9',
      },
    },
    // The shared outset focus and invalid rings, for every variant but the glass ones.
    compoundVariants: [
      {
        variant: ['default', 'outline', 'secondary', 'ghost', 'destructive', 'link'],
        class:
          'focus-visible:ring-3 aria-invalid:border-destructive aria-invalid:ring-3 aria-invalid:ring-destructive/20 dark:aria-invalid:border-destructive/50 dark:aria-invalid:ring-destructive/40',
      },
      {
        variant: ['default', 'outline', 'secondary', 'ghost', 'link'],
        class: 'focus-visible:border-ring focus-visible:ring-ring/30',
      },
    ],
    defaultVariants: {
      variant: 'default',
      size: 'default',
    },
  },
);

function Button({
  className,
  variant = 'default',
  size = 'default',
  asChild = false,
  ...props
}: React.ComponentProps<'button'> &
  VariantProps<typeof buttonVariants> & {
    asChild?: boolean;
  }) {
  const Comp = asChild ? Slot.Root : 'button';

  return (
    <Comp
      data-slot="button"
      data-variant={variant}
      data-size={size}
      className={cn(buttonVariants({ variant, size, className }))}
      {...props}
    />
  );
}

export { Button };
