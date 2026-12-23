import { useEffect, useRef } from "ardo/react";
import { MonoModal, type MonoModalProps } from "ferramenta-family/monografie";

/** The shared modal, which takes the keyboard focus while open and returns it when closed. */
export function Dialog(props: MonoModalProps) {
  const { open } = props;
  const frameRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const opener = document.activeElement;
    frameRef.current?.querySelector("button")?.focus();
    return () => {
      if (opener instanceof HTMLElement) opener.focus();
    };
  }, [open]);
  return (
    <div ref={frameRef} className="flx-dialog">
      <MonoModal {...props} />
    </div>
  );
}
