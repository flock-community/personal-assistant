import { useEffect, useRef, type ReactNode } from "react";

/** A modal question: the browser holds focus inside it and Esc closes it. The buttons are the caller's. */
export function ConfirmDialog({ label, onClose, children }: { label: string; onClose: () => void; children: ReactNode }) {
  const dialogRef = useRef<HTMLDialogElement>(null);

  useEffect(() => {
    dialogRef.current?.showModal();
  }, []);

  return (
    <dialog ref={dialogRef} aria-label={label} className="confirm-dialog hud-popover" onClose={onClose}>
      <div className="flex flex-col gap-3 p-4">
        <h2 className="page-heading m-0">{label}</h2>
        {children}
      </div>
    </dialog>
  );
}
