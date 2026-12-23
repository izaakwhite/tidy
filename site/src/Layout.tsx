import type { ReactNode } from "react";
import type { Page } from "./App";
import { ThemeToggle } from "./ThemeToggle";

export const REPO = "https://github.com/izaakwhite/tidy";

const link = "wipe-underline";

export function Header({ page }: { page: Page }) {
  const current = (target: Page) => (target === page ? "page" : undefined);
  return (
    <header className="bg-pink text-ink">
      <div className="shell flex flex-wrap items-center justify-between gap-4 py-5 sm:gap-6">
        <a href="/tidy/" aria-current={current("home")} className="pop-link font-mono text-lead leading-tight font-bold">
          tidy
        </a>
        <nav className="order-last flex w-full gap-4 font-medium max-[359px]:text-code sm:order-none sm:ml-auto sm:w-auto sm:gap-6">
          <a href="/tidy/#install" className={link}>Install</a>
          <a href="/tidy/changes/" aria-current={current("changes")} className={link}>
            Changes
          </a>
          <a href="/tidy/style/" aria-current={current("style")} className={link}>Style guide</a>
          <a href={REPO} className={link}>GitHub</a>
        </nav>
        <ThemeToggle className="-my-2 -mr-2.5" />
      </div>
    </header>
  );
}

export function Footer() {
  return (
    <footer className="border-t border-line text-dim">
      <div className="shell flex flex-wrap justify-between gap-x-8 gap-y-2 py-8">
        <p>MIT licensed. Made by Izaak W. White.</p>
        <p className="flex gap-6">
          <a href={`${REPO}/issues`} className={link}>Report a wrong finding</a>
          <a href="/tidy/style/" className={link}>Style guide</a>
        </p>
      </div>
    </footer>
  );
}

export function PageTitle({ children, note }: { children: ReactNode; note: string }) {
  return (
    <div className="bg-pink text-ink">
      <div className="shell pt-10 pb-14 md:pt-16 md:pb-20">
        <h1 className="text-display font-extrabold tracking-tight">{children}</h1>
        <p className="mt-6 max-w-[34em] text-lead">{note}</p>
      </div>
    </div>
  );
}

export function Section({ id, title, intro, children }: { id?: string; title: string; intro?: ReactNode; children: ReactNode }) {
  return (
    <section id={id} className="shell grid gap-x-12 gap-y-8 py-14 md:py-20 lg:grid-cols-[19rem_minmax(0,1fr)]">
      <div>
        <h2 className="text-heading font-bold tracking-tight text-balance">{title}</h2>
        {intro && <div className="mt-4 text-dim">{intro}</div>}
      </div>
      <div className="min-w-0">{children}</div>
    </section>
  );
}
