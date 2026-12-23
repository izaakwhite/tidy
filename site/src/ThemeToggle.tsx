function toggle() {
  const root = document.documentElement;
  const systemTheme = matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
  const next = (root.dataset.theme ?? systemTheme) === "dark" ? "light" : "dark";
  const apply = () => {
    root.dataset.theme = next;
  };
  try {
    localStorage.setItem("tidy-theme", next);
  } catch {}
  if (document.startViewTransition && !matchMedia("(prefers-reduced-motion: reduce)").matches) {
    document.startViewTransition(apply);
  } else {
    apply();
  }
}

const icon = "col-start-1 row-start-1 size-6 transition-[rotate,scale,opacity] duration-300 ease-out motion-reduce:transition-none";

export function ThemeToggle({ className }: { className: string }) {
  return (
    <button type="button" onClick={toggle} aria-label="Switch between light and dark mode" className={`grid size-11 cursor-pointer place-items-center ${className}`}>
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" className={`${icon} dark:scale-50 dark:-rotate-90 dark:opacity-0`}>
        <path d="M20 14.5A8.5 8.5 0 0 1 9.5 4a8.5 8.5 0 1 0 10.5 10.5Z" />
      </svg>
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true" className={`${icon} scale-50 rotate-90 opacity-0 dark:scale-100 dark:rotate-0 dark:opacity-100`}>
        <circle cx="12" cy="12" r="4" />
        <path d="M12 2v2M12 20v2M2 12h2M20 12h2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4" />
      </svg>
    </button>
  );
}
