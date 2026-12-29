import type { ReactNode } from 'react';

// The site's own line drawings on a 24 px square: the one place an icon is drawn.
const ICONS = {
  notes: <><rect x="4" y="4" width="16" height="6" rx="1.5" /><rect x="4" y="14" width="16" height="6" rx="1.5" /><path d="M7 7h6M7 17h9" /></>,
  tree: <><circle cx="12" cy="5" r="2" /><circle cx="6" cy="19" r="2" /><circle cx="18" cy="19" r="2" /><path d="M12 7v5M12 12l-6 5M12 12l6 5" /></>,
  copy: <><rect x="8" y="8" width="11" height="11" rx="2" /><path d="M5 15V6a1 1 0 0 1 1-1h9" /></>,
  check: <path d="M5 12.5l4.5 4.5L19 7.5" />,
  shield: <path d="M12 3l7 3v6c0 4.5-3 7.5-7 9-4-1.5-7-4.5-7-9V6z" />,
  machine: <><rect x="4" y="5" width="16" height="11" rx="2" /><path d="M9 20h6M12 16v4" /></>,
  sun: <><circle cx="12" cy="12" r="4" /><path d="M12 3v2M12 19v2M3 12h2M19 12h2M5.6 5.6l1.4 1.4M17 17l1.4 1.4M18.4 5.6L17 7M7 17l-1.4 1.4" /></>,
  warn: <path d="M12 4l9 16H3zM12 10v4M12 17h.01" />,
  person: <><circle cx="12" cy="8" r="3.5" /><path d="M5 20a7 7 0 0 1 14 0" /></>,
  key: <><circle cx="8" cy="14" r="3.5" /><path d="M10.5 11.5L19 4M15 8l2.5 2.5" /></>,
  window: <><rect x="3" y="5" width="18" height="14" rx="2" /><path d="M3 9h18" /></>,
  bot: <><rect x="5" y="8" width="14" height="10" rx="3" /><path d="M12 8V4.5M9.5 13h.01M14.5 13h.01" /><circle cx="12" cy="3.6" r="1" /></>,
} satisfies Record<string, ReactNode>;

export type IconName = keyof typeof ICONS;

/** Decorative: the words beside it say what it means. */
export function Icon({ name }: { name: IconName }) {
  return (
    <svg className="ico" viewBox="0 0 24 24" aria-hidden="true">
      {ICONS[name]}
    </svg>
  );
}
