import { useEffect, useRef, type ReactNode } from "react";

/** A modal question: the browser holds focus inside it and Esc closes it. The buttons are the caller's. */
export function ConfirmDialog({
  label,
  onClose,
  children,
  closing = false,
}: {
  label: string;
  onClose: () => void;
  children: ReactNode;
  /** It fades out: the caller unmounts it once --dur-exit has passed. */
  closing?: boolean;
}) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const closedByCleanup = useRef(0);

  // Closing the dialog before it unmounts, and focusing what opened it, keeps focus from falling to the body.
  useEffect(() => {
    const dialog = dialogRef.current;
    const opener = document.activeElement instanceof HTMLElement ? document.activeElement : undefined;
    dialog?.showModal();
    return () => {
      if (dialog?.open) closedByCleanup.current += 1;
      dialog?.close();
      if (opener?.isConnected) opener.focus();
    };
  }, []);

  function closed() {
    // The close event of an unmount (or of the effect running twice in development) is not the user's.
    if (closedByCleanup.current > 0) closedByCleanup.current -= 1;
    else onClose();
  }

  return (
    <dialog
      ref={dialogRef}
      aria-label={label}
      className="confirm-dialog hud-popover"
      data-closing={closing || undefined}
      onClose={closed}
    >
      <div className="flex flex-col gap-3 p-4">
        <h2 className="page-heading m-0">{label}</h2>
        {children}
      </div>
    </dialog>
  );
}
