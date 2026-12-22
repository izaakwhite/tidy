import { type Change, type ChangeType, loadReleases } from "./changesets";
import { PageTitle } from "./Layout";

const releases = loadReleases();
const titles: Record<ChangeType, string> = { added: "Added", changed: "Changed", fixed: "Fixed", internal: "" };
const tones: Record<ChangeType, string> = { added: "text-use", changed: "text-move", fixed: "text-duplicate", internal: "" };

function Text({ children }: { children: string }) {
  return children.split("`").map((part, i) =>
    i % 2 ? <code key={i} className="font-mono text-code font-medium">{part}</code> : part,
  );
}

function groupByType(changes: Change[]) {
  return [...new Set(changes.map((change) => change.type))].map((type) => ({
    type,
    texts: changes.filter((change) => change.type === type).map((change) => change.text),
  }));
}

const formatDate = (iso: string) =>
  new Date(`${iso}T00:00:00Z`).toLocaleDateString("en-US", { year: "numeric", month: "long", day: "numeric", timeZone: "UTC" });

export function Changes() {
  return (
    <>
      <PageTitle note="Every change set to tidy, newest first.">Changes</PageTitle>
      <div className="shell">
        {releases.map(({ version, date, changes }) => (
          <section
            key={version}
            id={version}
            className="grid gap-x-12 gap-y-6 border-b border-line py-12 last:border-b-0 lg:grid-cols-[19rem_minmax(0,1fr)]"
          >
            <div>
              <h2 className="text-heading font-bold tracking-tight">{version === "next" ? "Next" : version}</h2>
              <p className="mt-1 text-dim">
                {date ? <time dateTime={date}>{formatDate(date)}</time> : "Not released yet"}
              </p>
            </div>
            <ul className="grid gap-8">
              {groupByType(changes).map(({ type, texts }) => (
                <li key={type} className="grid gap-x-6 gap-y-2 md:grid-cols-[6rem_minmax(0,1fr)]">
                  <h3 className={`font-mono text-code leading-[1.94] font-bold ${tones[type]}`}>{titles[type]}</h3>
                  <ul className="grid max-w-[40em] gap-3">
                    {texts.map((text) => <li key={text}><Text>{text}</Text></li>)}
                  </ul>
                </li>
              ))}
            </ul>
          </section>
        ))}
      </div>
    </>
  );
}
