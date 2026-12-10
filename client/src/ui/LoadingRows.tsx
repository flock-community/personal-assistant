import type { ReactNode } from "react";

/**
 * A list that is still loading: `count` placeholder rows shaped like the real ones (`row`, drawn with `.skeleton`),
 * hidden from assistive tech, and the loading text read out instead.
 */
export function LoadingRows({ label, count = 4, row, className = "" }: { label: string; count?: number; row: ReactNode; className?: string }) {
  return (
    <div aria-busy="true" className={className}>
      <p role="status" className="sr-only">
        {label}
      </p>
      {Array.from({ length: count }, (_, index) => (
        <div key={index} aria-hidden="true">
          {row}
        </div>
      ))}
    </div>
  );
}
