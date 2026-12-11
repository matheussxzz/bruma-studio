// Conjunto único de ícones de linha (traço 1.5, 16px por padrão) no espírito do SF Symbols / lucide.
// Cada ícone herda a cor do texto ao redor.

type IconName =
  | "back"
  | "play"
  | "stop"
  | "rewind"
  | "settings"
  | "image"
  | "wand"
  | "refresh"
  | "folder"
  | "lock"
  | "check"
  | "x"
  | "send"
  | "mic"
  | "headphones"
  | "shuffle"
  | "users"
  | "moon"
  | "waves"
  | "feather"
  | "focus"
  | "circle-dot"
  | "storm"
  | "undo"
  | "export"
  | "sparkle-off"
  | "eye"
  | "move"
  | "drop"
  | "pulse"
  | "shield";

const PATHS: Record<IconName, string[]> = {
  back: ["M15 18l-6-6 6-6"],
  play: ["M7 5l11 7-11 7z"],
  stop: ["M7 7h10v10H7z"],
  rewind: ["M11 18l-7-6 7-6v12z", "M20 18l-7-6 7-6v12z"],
  settings: [
    "M12 15a3 3 0 100-6 3 3 0 000 6z",
    "M19.4 15a1.6 1.6 0 00.3 1.8l.1.1a2 2 0 11-2.8 2.8l-.1-.1a1.6 1.6 0 00-1.8-.3 1.6 1.6 0 00-1 1.5V21a2 2 0 11-4 0v-.1a1.6 1.6 0 00-1-1.5 1.6 1.6 0 00-1.8.3l-.1.1a2 2 0 11-2.8-2.8l.1-.1a1.6 1.6 0 00.3-1.8 1.6 1.6 0 00-1.5-1H3a2 2 0 110-4h.1a1.6 1.6 0 001.5-1 1.6 1.6 0 00-.3-1.8l-.1-.1a2 2 0 112.8-2.8l.1.1a1.6 1.6 0 001.8.3H9a1.6 1.6 0 001-1.5V3a2 2 0 114 0v.1a1.6 1.6 0 001 1.5 1.6 1.6 0 001.8-.3l.1-.1a2 2 0 112.8 2.8l-.1.1a1.6 1.6 0 00-.3 1.8V9a1.6 1.6 0 001.5 1H21a2 2 0 110 4h-.1a1.6 1.6 0 00-1.5 1z",
  ],
  image: ["M4 5h16v14H4z", "M4 16l5-5 4 4 2-2 5 5", "M15.5 9.5h.01"],
  wand: ["M15 4V2", "M15 10V8", "M12 5h-2", "M20 5h-2", "M3 21l12-12", "M17.8 7.2l1.4-1.4"],
  refresh: ["M20 11a8 8 0 10-2.3 5.7", "M20 4v7h-7"],
  folder: ["M3 7a2 2 0 012-2h4l2 2h8a2 2 0 012 2v8a2 2 0 01-2 2H5a2 2 0 01-2-2z"],
  lock: ["M6 11h12v9H6z", "M8.5 11V8a3.5 3.5 0 017 0v3"],
  check: ["M5 12.5l4.5 4.5L19 7.5"],
  x: ["M6 6l12 12", "M18 6L6 18"],
  send: ["M4 12l16-8-6 16-2.5-6.5z", "M11.5 13.5L20 4"],
  mic: ["M12 3a3 3 0 00-3 3v6a3 3 0 006 0V6a3 3 0 00-3-3z", "M5 11a7 7 0 0014 0", "M12 18v3"],
  headphones: ["M4 15v-3a8 8 0 0116 0v3", "M4 15h3v5H5a1 1 0 01-1-1z", "M20 15h-3v5h2a1 1 0 001-1z"],
  shuffle: ["M16 4h4v4", "M4 20L20 4", "M20 16v4h-4", "M15 15l5 5", "M4 4l5 5"],
  users: ["M9 11a3.5 3.5 0 100-7 3.5 3.5 0 000 7z", "M2.5 20a6.5 6.5 0 0113 0", "M16 4.3a3.5 3.5 0 010 6.4", "M18.5 14.5a6.5 6.5 0 013 5.5"],
  moon: ["M20 14.5A8 8 0 019.5 4a8 8 0 1010.5 10.5z"],
  waves: ["M3 8c3-2 6 2 9 0s6-2 9 0", "M3 13c3-2 6 2 9 0s6-2 9 0", "M3 18c3-2 6 2 9 0s6-2 9 0"],
  feather: ["M20 4C12 4 6 9 6 17v3", "M6 17c6 0 11-4 12-10", "M10 13h5"],
  focus: ["M12 15a3 3 0 100-6 3 3 0 000 6z", "M12 3v3", "M12 18v3", "M3 12h3", "M18 12h3"],
  "circle-dot": ["M12 20a8 8 0 100-16 8 8 0 000 16z", "M12 13a1 1 0 100-2 1 1 0 000 2z"],
  storm: ["M7 15a4 4 0 01-.5-8A5.5 5.5 0 0117 7.5 3.5 3.5 0 0117 15", "M12 12l-2 4h4l-2 4"],
  undo: ["M9 14L4 9l5-5", "M4 9h11a5 5 0 010 10h-3"],
  export: ["M12 4v11", "M7.5 8.5L12 4l4.5 4.5", "M5 14v5h14v-5"],
  "sparkle-off": ["M12 4v4", "M12 16v4", "M4 12h4", "M16 12h4"],
  eye: ["M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12z", "M12 14.5a2.5 2.5 0 100-5 2.5 2.5 0 000 5z"],
  move: ["M5 12h14", "M8 9l-3 3 3 3", "M16 9l3 3-3 3"],
  drop: ["M12 3s6 6.5 6 11a6 6 0 01-12 0c0-4.5 6-11 6-11z"],
  pulse: ["M3 12h4l2-5 4 10 2-5h6"],
  shield: ["M12 3l7 3v5c0 4.5-3 8-7 10-4-2-7-5.5-7-10V6z", "M9 12l2 2 4-4"],
};

export function Icon({
  name,
  size = 16,
  className,
  title,
}: {
  name: IconName;
  size?: number;
  className?: string;
  title?: string;
}) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.5}
      strokeLinecap="round"
      strokeLinejoin="round"
      className={`icon ${className ?? ""}`}
      aria-hidden={title ? undefined : true}
      role={title ? "img" : undefined}
    >
      {title && <title>{title}</title>}
      {PATHS[name].map((d, i) => (
        <path key={i} d={d} />
      ))}
    </svg>
  );
}

export type { IconName };
