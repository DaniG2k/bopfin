import { createContext, useCallback, useContext, useRef, useState, type ReactNode } from "react";
import { CircleAlert, CircleCheck, Info } from "lucide-react";
import type { ToastTone } from "../lib/audioEngine";

interface Toast {
  id: number;
  message: string;
  tone: ToastTone;
}

type Notify = (message: string, tone?: ToastTone) => void;

const ToastContext = createContext<Notify>(() => undefined);

const ICONS = {
  info: <Info className="size-4 text-muted" aria-hidden />,
  success: <CircleCheck className="size-4 text-green" aria-hidden />,
  error: <CircleAlert className="size-4 text-danger" aria-hidden />,
};

export function ToastProvider({ children }: { children: ReactNode }) {
  const [toasts, setToasts] = useState<Toast[]>([]);
  const seq = useRef(0);

  const notify = useCallback<Notify>((message, tone = "info") => {
    const id = ++seq.current;
    setToasts((list) => [...list.slice(-2), { id, message, tone }]);
    window.setTimeout(() => setToasts((list) => list.filter((toast) => toast.id !== id)), tone === "error" ? 5200 : 3200);
  }, []);

  return (
    <ToastContext value={notify}>
      {children}
      <div
        className="pointer-events-none fixed inset-x-0 bottom-28 z-[110] flex flex-col items-center gap-2 px-4"
        role="status"
        aria-live="polite"
      >
        {toasts.map((toast) => (
          <div
            key={toast.id}
            className="glass animate-rise pointer-events-auto flex max-w-md items-center gap-2.5 rounded-full border border-edge px-4 py-2.5 text-sm font-medium text-ink shadow-panel"
          >
            {ICONS[toast.tone]}
            <span className="truncate">{toast.message}</span>
          </div>
        ))}
      </div>
    </ToastContext>
  );
}

export function useToast(): Notify {
  return useContext(ToastContext);
}
