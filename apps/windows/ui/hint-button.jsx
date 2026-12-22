import { Button as Control } from '@atd/ui/components/button';

// Preserve the accessible name of icon-only actions without opening hover popups.
export function Button({ title, ...props }) {
  return <Control title="" aria-label={title} {...props} />;
}
