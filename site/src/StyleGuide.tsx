import { Demo } from "./Demo";
import { PageTitle, Section } from "./Layout";
import { Commands } from "./Terminal";

const colors = [
  { name: "pink", swatch: "bg-pink", use: "Headers and the one main button. Text on it is always ink." },
  { name: "ink", swatch: "bg-ink", use: "Text on pink, and the code panels." },
  { name: "page", swatch: "bg-page", use: "Behind everything else. Switches with dark mode." },
  { name: "line", swatch: "bg-line", use: "Rules between rows." },
  { name: "flag", swatch: "bg-flag", use: "The flagged word in the headline, on a streak of white paint. Never red on pink." },
  { name: "lift", swatch: "bg-lift", use: "The solid shadow under the demo panels." },
  { name: "duplicate", swatch: "bg-duplicate", use: "Duplicate findings." },
  { name: "use", swatch: "bg-use", use: "Should-use findings." },
  { name: "move", swatch: "bg-move", use: "Should-move findings." },
];

const type = [
  { name: "display", className: "text-display font-extrabold tracking-tight", sample: "Page title" },
  { name: "heading", className: "text-heading font-bold tracking-tight", sample: "Section title" },
  { name: "lead", className: "text-lead", sample: "The one sentence under a title." },
  { name: "body", className: "text-body", sample: "Everything you read at length." },
  { name: "code", className: "font-mono text-code", sample: 'class="btn primary"' },
];

const rules = [
  "Corners are square. No gradients. The only icon is the sun and moon switch in the header.",
  "Carets point at the thing being talked about, as they do in tidy's own output. Use them only in code and output.",
  "Color carries meaning. Red, pink and blue-green name a kind of finding and are not used as decoration.",
  "Code in the demo panels uses VS Code's dark theme colors, and nothing else does.",
  "Rows and rules, not cards. The two demo panels are the exception: they have a border and a solid shadow, and lift when you point at them.",
  "The tidy link in the header has a border and a solid shadow, and lifts when you point at it.",
  "Examples are real tidy output.",
  "Say what tidy does in plain words. No slogans, no superlatives, no numbers we can't reproduce.",
];

export function StyleGuide() {
  return (
    <>
      <PageTitle note="The source of truth for this site. Pages use these tokens and parts, and nothing else.">Style guide</PageTitle>
      <Section title="Rules">
        <ul className="grid gap-3 text-lead">
          {rules.map((rule) => <li key={rule}>{rule}</li>)}
        </ul>
      </Section>
      <Section title="Color">
        <ul className="border-t border-line">
          {colors.map(({ name, swatch, use }) => (
            <li key={name} className="grid grid-cols-[4rem_minmax(0,1fr)] items-center gap-x-4 gap-y-1 border-b border-line py-3 sm:grid-cols-[4rem_7rem_minmax(0,1fr)]">
              <span className={`row-span-2 h-12 border border-line sm:row-span-1 ${swatch}`} />
              <code className="font-mono text-code">{name}</code>
              <span>{use}</span>
            </li>
          ))}
        </ul>
      </Section>
      <Section title="Type" intro={<p>Schibsted Grotesk for reading, JetBrains Mono for code.</p>}>
        <ul className="border-t border-line">
          {type.map(({ name, className, sample }) => (
            <li key={name} className="grid gap-2 border-b border-line py-5">
              <code className="font-mono text-code text-dim">{name}</code>
              <span className={className}>{sample}</span>
            </li>
          ))}
        </ul>
      </Section>
      <Section title="Parts">
        <div className="grid gap-8">
          <Commands label="shell" lines={["npx tidy -n"]} />
          <Demo />
        </div>
      </Section>
    </>
  );
}
