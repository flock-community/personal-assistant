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
  send: <path d="M8 13.5V2.5M3.5 7L8 2.5 12.5 7" />,
  close: <path d="M4 4l8 8M12 4l-8 8" />,
  check: <path d="M3 8.5l3.25 3.25L13 5" />,
  copy: <path d="M5.5 5.5h8v8h-8zM10.5 2.5h-8v8" />,
  pencil: <path d="M2.5 13.5l.75-3 7.5-7.5 2.25 2.25-7.5 7.5zM9.5 4.25l2.25 2.25" />,
  trash: <path d="M2.5 4h11M6 4V2.5h4V4M3.75 4l.75 9.5h7l.75-9.5M6.5 6.5v4.5M9.5 6.5v4.5" />,
  play: <path d="M4.5 2.75v10.5L13 8z" />,
  clock: (
    <>
      <circle cx="8" cy="8" r="6" />
      <path d="M8 4.5V8l2.5 1.75" />
    </>
  ),
  decide: <path d="M8 14V9.5M8 9.5L3.5 5V2.5M8 9.5L12.5 5V2.5M1.75 4.25L3.5 2.5l1.75 1.75M10.75 4.25l1.75-1.75 1.75 1.75" />,
  alarm: (
    <>
      <circle cx="8" cy="8.75" r="5" />
      <path d="M8 6.25v2.5l1.75 1.25M2 3.75L3.75 2M14 3.75L12.25 2M4.5 13l-1 1.25M11.5 13l1 1.25" />
    </>
  ),
  agents: <path d="M1.5 8h8M6.5 5l3 3-3 3M13 3v10" />,
  repeat: <path d="M2.5 7.5V5h9.5M10 3l2 2-2 2M13.5 8.5V11H4M6 13l-2-2 2-2" />,
  spark: <path d="M8 1.5v3.5M8 11v3.5M1.5 8H5M11 8h3.5M3.75 3.75l2 2M10.25 10.25l2 2M3.75 12.25l2-2M10.25 5.75l2-2" />,
  reactor: (
    <>
      <circle cx="8" cy="8" r="6" />
      <circle cx="8" cy="8" r="2.25" />
      <path d="M8 2v1.75M8 12.25V14M2 8h1.75M12.25 8H14" />
    </>
  ),
  idle: <path d="M13 9.5A5.5 5.5 0 1 1 6.5 3a4.5 4.5 0 0 0 6.5 6.5z" />,
  warning: <path d="M8 1.75l6.5 12H1.5zM8 6v4M8 11.75v.5" />,
  features: <path d="M2 2h5v5H2zM9 2h5v5H9zM2 9h5v5H2zM11.5 9v5M9 11.5h5" />,
  settings: (
    <>
      <path d="M8.87 2.77L9.78 1.13L11.6 1.88L11.08 3.69A5.3 5.3 0 0 1 12.31 4.92L14.12 4.4L14.87 6.22L13.23 7.13A5.3 5.3 0 0 1 13.23 8.87L14.87 9.78L14.12 11.6L12.31 11.08A5.3 5.3 0 0 1 11.08 12.31L11.6 14.12L9.78 14.87L8.87 13.23A5.3 5.3 0 0 1 7.13 13.23L6.22 14.87L4.4 14.12L4.92 12.31A5.3 5.3 0 0 1 3.69 11.08L1.88 11.6L1.13 9.78L2.77 8.87A5.3 5.3 0 0 1 2.77 7.13L1.13 6.22L1.88 4.4L3.69 4.92A5.3 5.3 0 0 1 4.92 3.69L4.4 1.88L6.22 1.13L7.13 2.77A5.3 5.3 0 0 1 8.87 2.77Z" strokeWidth="1.25" strokeLinejoin="round" />
      <circle cx="8" cy="8" r="2.25" />
    </>
  ),
  grip:<path d="M6 3.5h.01M10 3.5h.01M6 8h.01M10 8h.01M6 12.5h.01M10 12.5h.01" />,
  more: <path d="M3.5 8h.01M8 8h.01M12.5 8h.01" />,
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
