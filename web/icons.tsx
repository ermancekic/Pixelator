import type { ReactNode } from 'react';

const paths: Record<string, ReactNode> = {
  pencil: (
    <>
      <path d="m4 16-1 5 5-1L20 8l-4-4Z" />
      <path d="m14 6 4 4" />
    </>
  ),
  eraser: (
    <>
      <path d="m4 13 9-9 7 7-9 9H7l-4-4Z" />
      <path d="m8 9 7 7M11 20h10" />
    </>
  ),
  fill: (
    <>
      <path d="m5 5 11 11M7 3l11 11-7 7L1 11Z" />
      <path d="M20 13s-3 3-3 5a3 3 0 0 0 6 0c0-2-3-5-3-5Z" />
    </>
  ),
  dropper: (
    <>
      <path d="m14 5 5 5M3 21l2-6L17 3l4 4L9 19Z" />
      <path d="m4 16 4 4" />
    </>
  ),
  line: (
    <>
      <path d="m4 20 16-16" />
      <path d="M3 17v4h4M17 3h4v4" />
    </>
  ),
  rect: <rect x="4" y="5" width="16" height="14" rx="1" />,
  ellipse: <ellipse cx="12" cy="12" rx="9" ry="7" />,
  selection: <rect x="4" y="4" width="16" height="16" strokeDasharray="3 3" />,
  move: (
    <>
      <path d="M12 2v20M2 12h20m-13-7 3-3 3 3M9 19l3 3 3-3M5 9l-3 3 3 3m14-6 3 3-3 3" />
    </>
  ),
  plus: <path d="M12 5v14M5 12h14" />,
  close: <path d="m6 6 12 12M6 18 18 6" />,
  download: (
    <>
      <path d="M12 3v12m-5-5 5 5 5-5M4 15v6h16v-6" />
    </>
  ),
  undo: (
    <>
      <path d="M8 4 3 9l5 5M3 9h11a7 7 0 0 1 0 14" />
    </>
  ),
  redo: (
    <>
      <path d="m16 4 5 5-5 5m5-5H10a7 7 0 0 0 0 14" />
    </>
  ),
  grid: (
    <>
      <rect x="3" y="3" width="18" height="18" rx="1" />
      <path d="M9 3v18m6-18v18M3 9h18M3 15h18" />
    </>
  ),
  eye: (
    <>
      <path d="M2 12s4-7 10-7 10 7 10 7-4 7-10 7S2 12 2 12Z" />
      <circle cx="12" cy="12" r="3" />
    </>
  ),
  hidden: (
    <>
      <path d="m3 3 18 18M9 5c7-2 13 7 13 7l-3 4M15 19C8 21 2 12 2 12l3-4" />
    </>
  ),
  lock: (
    <>
      <rect x="5" y="10" width="14" height="11" rx="2" />
      <path d="M8 10V6a4 4 0 0 1 8 0v4" />
    </>
  ),
  unlock: (
    <>
      <rect x="5" y="10" width="14" height="11" rx="2" />
      <path d="M8 10V6a4 4 0 0 1 7-3" />
    </>
  ),
  trash: (
    <>
      <path d="M3 6h18M9 6V3h6v3M6 6l1 15h10l1-15M10 10v7m4-7v7" />
    </>
  ),
  layers: (
    <>
      <path d="m12 2 10 6-10 6L2 8Zm-9 11 9 6 9-6M3 18l9 5 9-5" />
    </>
  ),
  folder: <path d="M2 6h8l2 3h10v12H2Z" />,
  search: (
    <>
      <circle cx="10" cy="10" r="6" />
      <path d="m15 15 6 6" />
    </>
  ),
  spark: (
    <>
      <path d="m12 2 3 7 7 3-7 3-3 7-3-7-7-3 7-3Z" />
      <path d="M21 2v4m-2-2h4" />
    </>
  ),
  copy: (
    <>
      <rect x="8" y="8" width="13" height="13" rx="2" />
      <path d="M16 8V3H3v13h5" />
    </>
  ),
  history: (
    <>
      <path d="M3 11a9 9 0 1 1 3 8M3 3v8h8" />
      <path d="M12 7v6l4 2" />
    </>
  ),
  arrow: <path d="m7 14 5-5 5 5" />,
  import: (
    <>
      <path d="M12 15V3m-5 5 5-5 5 5M4 14v7h16v-7" />
    </>
  ),
  check: <path d="m5 12 4 4L19 6" />,
  hand: (
    <path d="M8 12V5a2 2 0 0 1 4 0v7-9a2 2 0 0 1 4 0v9-7a2 2 0 0 1 4 0v11c0 4-3 6-7 6h-1c-2 0-4-1-5-3l-4-5a2 2 0 0 1 3-3l2 3" />
  ),
  keyboard: (
    <>
      <rect x="2" y="5" width="20" height="14" rx="2" />
      <path d="M6 9h1m4 0h1m4 0h1M6 12h1m4 0h1m4 0h1M7 16h10" />
    </>
  ),
  server: (
    <>
      <rect x="3" y="3" width="18" height="7" rx="2" />
      <rect x="3" y="14" width="18" height="7" rx="2" />
      <path d="M7 6.5h.01M7 17.5h.01M11 6.5h6M11 17.5h6" />
    </>
  ),
  play: <path d="m8 4 12 8-12 8Z" />,
  stop: <rect x="5" y="5" width="14" height="14" rx="1" />,
  pause: <path d="M8 5v14M16 5v14" />,
  onion: (
    <>
      <circle cx="9" cy="12" r="6" />
      <circle cx="15" cy="12" r="6" strokeDasharray="2 2" />
    </>
  ),
  tag: (
    <>
      <path d="M3 12V4h8l10 10-8 8Z" />
      <circle cx="7.5" cy="8.5" r="1.5" />
    </>
  ),
  'chevron-left': <path d="m15 5-7 7 7 7" />,
  'chevron-right': <path d="m9 5 7 7-7 7" />,
  film: (
    <>
      <rect x="3" y="4" width="18" height="16" rx="2" />
      <path d="M7 4v16M17 4v16M3 9h4m10 0h4M3 15h4m10 0h4" />
    </>
  ),
  shade: (
    <>
      <circle cx="12" cy="12" r="9" />
      <path d="M12 3a9 9 0 0 1 0 18Z" fill="currentColor" />
    </>
  ),
  polygon: <path d="m12 3 9 7-4 11H7L3 10Z" />,
  lasso: (
    <>
      <ellipse cx="13" cy="9" rx="8" ry="5.5" strokeDasharray="3 2.5" />
      <path d="M7 13c-2 1.5-2 4.5.5 5 2 .4 2.5 1.5 2 3" />
    </>
  ),
  wand: (
    <>
      <path d="m3 21 11-11" />
      <path d="m15 3 1.2 2.8L19 7l-2.8 1.2L15 11l-1.2-2.8L11 7l2.8-1.2Z" />
      <path d="M20 13v3m-1.5-1.5h3" />
    </>
  ),
  merge: (
    <>
      <path d="m12 2 9 5-9 5-9-5Z" />
      <path d="M12 15v7m-3-3 3 3 3-3" />
    </>
  ),
  flatten: (
    <>
      <path d="m12 3 9 5-9 5-9-5Z" />
      <path d="M3 17h18M3 21h18" />
    </>
  ),
  crop: (
    <>
      <path d="M6 2v16h16" />
      <path d="M2 6h16v16" />
    </>
  ),
  image: (
    <>
      <rect x="3" y="4" width="18" height="16" rx="2" />
      <circle cx="9" cy="10" r="2" />
      <path d="m21 17-5-5-9 8" />
    </>
  ),
  selector: <path d="m8 9 4-4 4 4M8 15l4 4 4-4" />,
  tile: (
    <>
      <rect x="3" y="3" width="8" height="8" rx="1" />
      <rect x="13" y="3" width="8" height="8" rx="1" />
      <rect x="3" y="13" width="8" height="8" rx="1" />
      <rect x="13" y="13" width="8" height="8" rx="1" fill="currentColor" />
    </>
  ),
  cube: (
    <>
      <path d="m12 2 9 5v10l-9 5-9-5V7Z" />
      <path d="m3 7 9 5 9-5M12 12v10" />
    </>
  ),
  palette: (
    <>
      <path d="M12 3a9 9 0 0 0 0 18c1.5 0 2-1 2-2s-1-1.5-1-2.5 1-1.5 2-1.5h2a4 4 0 0 0 4-4c0-4.5-4-8-9-8Z" />
      <circle cx="7.5" cy="11" r="1.2" />
      <circle cx="10" cy="7" r="1.2" />
      <circle cx="15" cy="7.5" r="1.2" />
    </>
  ),
  settings: (
    <>
      <circle cx="12" cy="12" r="3" />
      <path d="M12 2v3m0 14v3M2 12h3m14 0h3M4.9 4.9 7 7m10 10 2.1 2.1M4.9 19.1 7 17M17 7l2.1-2.1" />
    </>
  ),
  fit: (
    <>
      <path d="M3 8V3h5M16 3h5v5M21 16v5h-5M8 21H3v-5" />
      <rect x="8" y="8" width="8" height="8" rx="1" />
    </>
  ),
  export: (
    <>
      <path d="M12 15V3m-5 5 5-5 5 5" />
      <path d="M8 11H4v10h16V11h-4" />
    </>
  ),
  paste: (
    <>
      <rect x="5" y="4" width="14" height="17" rx="2" />
      <path d="M9 4V2h6v2M9 11h6M9 15h4" />
    </>
  ),
};
export function Icon({ name, size = 18 }: { name: string; size?: number }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.6"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      {paths[name] ?? paths.rect}
    </svg>
  );
}
export function IconButton({
  icon,
  label,
  active,
  children,
  className = '',
  ...props
}: {
  icon: string;
  label: string;
  active?: boolean;
  children?: ReactNode;
} & React.ButtonHTMLAttributes<HTMLButtonElement>) {
  return (
    <button
      className={`icon-button${active ? ' active' : ''} ${className}`}
      aria-label={label}
      aria-pressed={active}
      title={label}
      {...props}
    >
      <Icon name={icon} />
      {children}
    </button>
  );
}
