import { useState } from "react";

export function Commands({ lines, label }: { lines: string[]; label: string }) {
  const [copied, setCopied] = useState(false);
  const copy = async () => {
    await navigator.clipboard.writeText(lines.join("\n"));
    setCopied(true);
    setTimeout(() => setCopied(false), 1600);
  };
  return (
    <div className="bg-panel font-mono text-code text-panel-text dark:border dark:border-line">
      <div className="flex items-center justify-between border-b border-panel-line pl-4 text-panel-dim">
        <span>{label}</span>
        <button type="button" onClick={copy} className="min-h-11 cursor-pointer px-4 hover:text-panel-text">
          {copied ? "Copied" : "Copy"}
        </button>
      </div>
      <pre className="overflow-x-auto p-4" tabIndex={0}>{lines.join("\n")}</pre>
    </div>
  );
}

export function Output({ children }: { children: string }) {
  return (
    <pre tabIndex={0} className="overflow-x-auto bg-panel p-4 font-mono text-code text-panel-text dark:border dark:border-line">
      {children}
    </pre>
  );
}
