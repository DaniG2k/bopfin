import type { ReactNode } from "react";
import { BopfinLogo, ThemeSwitcher } from "./Navbar";

export function AuthBackdrop({ children, wide = false }: { children: ReactNode; wide?: boolean }) {
  return (
    <div className="flex min-h-dvh flex-col">
      <header className="flex items-center justify-between px-4 pt-6 md:px-12">
        <BopfinLogo />
        <ThemeSwitcher />
      </header>
      <main className="flex flex-1 items-center justify-center px-4 py-10">
        <div className={`animate-rise w-full ${wide ? "max-w-2xl" : "max-w-md"}`}>{children}</div>
      </main>
      <footer className="px-6 pb-6 text-center text-xs text-muted">Bopfin · your cinema and your music, on your own hardware</footer>
    </div>
  );
}
