import { useHotkeys } from '@tanstack/react-hotkeys';
export const defaults = {
  launcher: 'Alt+Space',
  capture: 'Control+Alt+X',
  selection: 'Control+Alt+S',
  toggle: 'Alt+Enter',
  new: 'Control+N',
  search: 'Control+K',
};
const local = ['toggle', 'new', 'search'];
export function useLocalShortcuts({ shortcuts, onAction, enabled }) {
  const keys = shortcuts?.keys || defaults;
  useHotkeys(
    local.map((id) => ({
      hotkey: keys[id],
      callback: (e) => {
        if (!e.defaultPrevented && !e.isComposing && !e.repeat) {
          e.preventDefault();
          onAction(id, e);
        }
      },
    })),
    {
      enabled,
      preventDefault: false,
      stopPropagation: false,
      ignoreInputs: false,
      platform: 'windows',
    },
  );
}
