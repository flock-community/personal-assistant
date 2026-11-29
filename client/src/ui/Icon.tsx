/** 16px line icons drawn in the stroke of the Header's icons (1.5, square caps), in the current text colour. */
const PATHS = {
  plus: <path d="M8 2.5v11M2.5 8h11" />,
  search: (
    <>
      <circle cx="7" cy="7" r="4.25" />
      <path d="M10.25 10.25L14 14" />
    </>
  ),
  mail: <path d="M1.75 3.5h12.5v9H1.75zM2 4l6 4.5L14 4" />,
  tasks: <path d="M6.5 3.5h7.5M6.5 8h7.5M6.5 12.5h7.5M2 3.5l1 1 1.75-2M2 8l1 1 1.75-2M2 12.5l1 1 1.75-2" />,
  calendar: <path d="M2 3.5h12v10.5H2zM2 6.75h12M5 1.5v3M11 1.5v3" />,
  notebook: <path d="M2.5 2h8.5v12H2.5zM11 4h2.5v10H5M5 5h3.5M5 7.5h3.5" />,
  records: <path d="M1.75 2.5h12.5v3H1.75zM2.75 5.5v8h10.5v-8M6 8.5h4" />,
  microphone: <path d="M6 1.75h4v8H6zM3.25 7.5a4.75 4.75 0 0 0 9.5 0M8 12.25v2.25" />,
  chevron: <path d="M4 6l4 4 4-4" />,
  close: <path d="M4 4l8 8M12 4l-8 8" />,
  settle: <path d="M8 2v7.5M5 6.5l3 3 3-3M2.5 11v2.5h11V11" />,
  unsettle: <path d="M8 9.5V2M5 5l3-3 3 3M2.5 11v2.5h11V11" />,
  pencil: <path d="M2.5 13.5l.75-3 7.5-7.5 2.25 2.25-7.5 7.5zM9.5 4.25l2.25 2.25" />,
  trash: <path d="M2.5 4h11M6 4V2.5h4V4M3.75 4l.75 9.5h7l.75-9.5M6.5 6.5v4.5M9.5 6.5v4.5" />,
  warning: <path d="M8 1.75l6.5 12H1.5zM8 6v4M8 11.75v.5" />,
  features: <path d="M2 2h5v5H2zM9 2h5v5H9zM2 9h5v5H2zM11.5 9v5M9 11.5h5" />,
  grip:<path d="M6 3.5h.01M10 3.5h.01M6 8h.01M10 8h.01M6 12.5h.01M10 12.5h.01" />,
};

export type IconName = keyof typeof PATHS;

export function Icon({ name, className = "h-4 w-4" }: { name: IconName; className?: string }) {
  return (
    <svg
      aria-hidden="true"
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.5"
      strokeLinecap="square"
      className={`flex-none ${className}`}
    >
      {PATHS[name]}
    </svg>
  );
}
