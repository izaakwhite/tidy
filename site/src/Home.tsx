import type { ReactNode } from "react";
import { Demo } from "./Demo";
import { REPO, Section } from "./Layout";
import { Commands, Output } from "./Terminal";

type Tone = "duplicate" | "use" | "move";

const tones: Record<Tone, string> = { duplicate: "text-duplicate", use: "text-use", move: "text-move" };

const borders: Record<Tone, string> = { duplicate: "border-duplicate", use: "border-use", move: "border-move" };

interface Check {
  code: string;
  says: string;
  auto?: boolean;
}

const groups: { name: string; tone: Tone; checks: Check[] }[] = [
  {
    name: "Duplicate",
    tone: "duplicate",
    checks: [
      { code: 'class="btn btn primary"', says: "The same class twice on one element.", auto: true },
      { code: ".alert { color: red; color: red }", says: "The same declaration twice in one rule.", auto: true },
      { code: 'class="p-2 p-4"', says: "Two utilities set the same property. Only one applies, and class order doesn't decide which." },
      { code: ".card-title { … }", says: "One selector defined in several files, or two selectors with identical bodies." },
    ],
  },
  {
    name: "Should use",
    tone: "use",
    checks: [
      { code: 'style="text-align: center; color: #333"', says: "An inline style that matches a class you already have, exactly or nearly." },
      { code: "sx={{ p: 2 }}", says: "The same for MUI. Spacing is converted, so this matches .pad-2 { padding: 16px }." },
    ],
  },
  {
    name: "Should move",
    tone: "move",
    checks: [
      { code: "style={{ width: 14, height: 14 }}", says: "The same inline style in several places, with no class for it yet." },
      { code: ".title { color: red !important }", says: "A rule that needs !important to beat an inline style. The color should live in one place." },
    ],
  },
];

function Checks() {
  return (
    <div className="grid gap-12">
      {groups.map((group) => (
        <div key={group.name}>
          <h3 className={`font-mono text-lead font-bold ${tones[group.tone]}`}>{group.name}</h3>
          <ul className={`mt-3 border-t-2 ${borders[group.tone]}`}>
            {group.checks.map((check) => (
              <li key={check.code} className="grid gap-x-8 gap-y-1 border-b border-line py-4 md:grid-cols-2">
                <code className="font-mono text-code break-words">{check.code}</code>
                <p>
                  {check.says}
                  {check.auto && <strong className="font-bold"> Fixed for you.</strong>}
                </p>
              </li>
            ))}
          </ul>
        </div>
      ))}
    </div>
  );
}

function Step({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div className="grid gap-3">
      <h3 className="text-lead font-bold">{title}</h3>
      {children}
    </div>
  );
}

const agentOutput = `ERROR duplicate/classes Card.tsx:3 | className="card shadow card" repeats "card" | fix: set className="card shadow" (auto-fixable: run tidy without --dry)
ERROR use/exact Card.tsx:4 | inline style {text-align:center;color:#333} equals .center-text (app.css:1) | fix: replace the style attribute with className="center-text"
ERROR duplicate/conflict Card.tsx:5 | p-2 and p-4 both set padding; only one applies (which one depends on Tailwind's CSS order, not class order) | fix: remove one of p-2 / p-4
ERROR duplicate/props app.css:7,app.css:9 | .notice sets \`padding: 12px\` twice (lines 7 and 9); redundant | fix: delete the first \`padding: 12px\` at line 7 (the later copy wins) (auto-fixable: run tidy without --dry)
SUMMARY errors=4 warnings=0 files=2 fixable=2 suggested=0 applied=0 time_ms=38.2`;

const inline = "font-mono text-code";

export function Home() {
  return (
    <>
      <div className="bg-pink text-ink">
        <div className="shell pt-10 md:pt-16">
          <h1 className="max-w-[11em] text-display leading-[1.12] font-extrabold tracking-tight">
            You already{" "}
            <span className="relative inline-block">
              wrote
              <span aria-hidden className="absolute inset-x-0 top-[3.45em] flex justify-between font-mono text-[0.3em] leading-none font-bold tracking-normal text-caret">
                {Array.from({ length: 14 }, (_, i) => <span key={i}>^</span>)}
              </span>
            </span>{" "}
            that class.
          </h1>
          <p className="mt-8 max-w-[34em] text-lead">
            tidy reads your stylesheets and your markup together, finds styling you have repeated, and fixes the safe
            cases before you commit.
          </p>
        </div>
        <div className="mt-12 bg-linear-to-b from-pink from-50% to-page to-50%">
          <div className="shell">
            <Demo />
          </div>
        </div>
      </div>

      <Section
        title="What it finds"
        intro={<p>CSS, SCSS, Less, HTML, React, Vue, Svelte, Astro, PHP, ERB, Handlebars and Twig. Tailwind and MUI are understood.</p>}
      >
        <Checks />
      </Section>

      <Section
        id="install"
        title="Install it as a hook"
        intro={
          <p>
            One native binary for Windows, macOS and Linux. Or{" "}
            <a href={`${REPO}/releases/latest`} className="underline underline-offset-4">download it</a>, or use the{" "}
            <a href={`${REPO}#pre-commit`} className="underline underline-offset-4">pre-commit framework or lint-staged</a>.
          </p>
        }
      >
        <div className="grid gap-10">
          <Step title="Add it to a project">
            <Commands label="shell" lines={["npm i -D @izaakwhite/tidy", "npx tidy -n"]} />
            <p className="text-dim">
              <code className={inline}>-n</code> only reports. Without it, tidy also applies the safe fixes.
            </p>
          </Step>
          <Step title="Run it on every commit">
            <Commands
              label=".git/hooks/pre-commit"
              lines={["#!/bin/sh", "exec npx tidy --staged --quiet"]}
            />
            <p className="text-dim">
              It checks the staged files against the whole repository, fixes what is safe and stages the result. Files
              with unstaged changes are reported but never rewritten.
            </p>
          </Step>
        </div>
      </Section>

      <Section
        title="Start with an old codebase"
        intro={<p>In version 0.4.0 and later.</p>}
      >
        <div className="grid gap-10">
          <Step title="Record what is there today">
            <Commands label="shell" lines={["npx tidy --baseline", "git add tidy-baseline.json"]} />
            <p className="text-dim">From then on, only new problems are reported and only new ones fail a commit.</p>
          </Step>
          <Step title="Share settings, silence exceptions">
            <Output>{`exclude = ["vendor/**", "tests/**"]\ndisable = ["duplicate/partial"]\nstrict  = true`}</Output>
            <p className="text-dim">
              That is a <code className={inline}>tidy.toml</code>. For a single exception, put{" "}
              <code className={inline}>tidy-ignore-next-line</code> in a comment above it.
            </p>
          </Step>
        </div>
      </Section>

      <Section
        title="Let your agent read it"
        intro={
          <p>
            <code className={inline}>--agent</code> prints one plain line per problem, each with the fix.
          </p>
        }
      >
        <Output>{agentOutput}</Output>
      </Section>

      <Section title="What it leaves alone">
        <ul className="grid gap-4 text-lead">
          <li>It never edits a class attribute that contains template code.</li>
          <li>It never swaps an inline style for a class unless you ask, because that can change how a page renders.</li>
          <li>It doesn't format or lint. Keep Prettier and Stylelint.</li>
        </ul>
      </Section>
    </>
  );
}
