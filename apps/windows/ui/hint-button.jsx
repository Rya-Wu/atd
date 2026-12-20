import { Button as Control } from '@atd/ui/components/button';
import { Tooltip, TooltipContent, TooltipTrigger } from '@atd/ui/components/tooltip';

export function Button({ title, ...props }) {
  const hint = title || (props.size?.startsWith('icon') && props['aria-label']);
  const button = <Control title="" {...props} />;
  if (!hint || props['aria-haspopup'] || props['data-slot']?.includes('trigger')) return button;
  return (
    <Tooltip>
      <TooltipTrigger asChild>{button}</TooltipTrigger>
      <TooltipContent sideOffset={6}>{hint}</TooltipContent>
    </Tooltip>
  );
}
