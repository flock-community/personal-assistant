import { useEffect, useState } from "react";

function useNow(intervalMs: number): Date {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const handle = setInterval(() => setNow(new Date()), intervalMs);
    return () => clearInterval(handle);
  }, [intervalMs]);
  return now;
}

/** The device's clock, as telemetry. Decoration for screen readers: the time is not news. */
export function Clock({ className = "" }: { className?: string }) {
  const now = useNow(1000);
  return (
    <time aria-hidden="true" dateTime={now.toISOString()} className={`tabular-nums ${className}`}>
      {now.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit", hourCycle: "h23" })}
    </time>
  );
}

export function DateStamp({ className = "" }: { className?: string }) {
  const now = useNow(60_000);
  return (
    <time dateTime={`${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, "0")}-${String(now.getDate()).padStart(2, "0")}`} className={`tabular-nums ${className}`}>
      {now.toLocaleDateString([], { weekday: "short", day: "2-digit", month: "short", year: "numeric" })}
    </time>
  );
}
