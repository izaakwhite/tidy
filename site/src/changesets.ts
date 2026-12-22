import releases from "../../changes/releases.json";

export type ChangeType = "added" | "changed" | "fixed" | "internal";

export interface Change {
  type: ChangeType;
  text: string;
}

export interface Release {
  version: string;
  date?: string;
  changes: Change[];
}

const files = import.meta.glob<string>("../../changes/*/*.md", { query: "?raw", import: "default", eager: true });
const order: ChangeType[] = ["added", "changed", "fixed"];

function parse(file: string, source: string): Change {
  const [first = "", ...rest] = source.trim().split(/\r?\n/);
  const type = first.match(/^type: (added|changed|fixed|internal)$/)?.[1];
  const text = rest.join(" ").trim();
  if (!type || !text) throw new Error(`${file}: expected "type: added|changed|fixed|internal" and then a description`);
  return { type: type as ChangeType, text };
}

function byVersion(a: Release, b: Release) {
  if (a.version === "next") return -1;
  if (b.version === "next") return 1;
  return b.version.localeCompare(a.version, "en", { numeric: true });
}

export function loadReleases(): Release[] {
  const dates: Record<string, string> = releases;
  const found = new Map<string, Change[]>();
  for (const [file, source] of Object.entries(files)) {
    const version = file.split("/").at(-2) ?? "next";
    const change = parse(file, source);
    if (change.type !== "internal") found.set(version, [...(found.get(version) ?? []), change]);
  }
  return [...found]
    .map(([version, changes]) => ({
      version,
      date: dates[version],
      changes: changes.sort((a, b) => order.indexOf(a.type) - order.indexOf(b.type)),
    }))
    .sort(byVersion);
}
