import { useState } from "react";
import { highlight, type Language } from "./highlight";

type Kind = "duplicate" | "use";

interface Finding {
  carets: [start: number, length: number][];
  kind: Kind;
  message: string;
  hint: string;
  fixed?: string;
}

interface Line {
  code: string;
  after?: string | null;
  finding?: Finding;
}

const card: Line[] = [
  { code: "export function Card({ title }) {" },
  { code: "  return (" },
  {
    code: '    <article className="card shadow card">',
    after: '    <article className="card shadow">',
    finding: {
      carets: [[36, 4]],
      kind: "duplicate",
      message: 'card repeated in className="card shadow card"',
      hint: 'className="card shadow"',
      fixed: 'removed duplicate class "card"',
    },
  },
  {
    code: '      <h2 style={{ textAlign: "center", color: "#333" }}>{title}</h2>',
    finding: {
      carets: [[10, 46]],
      kind: "use",
      message: "inline style is identical to .center-text",
      hint: "use .center-text",
    },
  },
  {
    code: '      <p className="p-2 text-sm p-4">Ships on Friday.</p>',
    finding: {
      carets: [[20, 3], [32, 3]],
      kind: "duplicate",
      message: "p-2 and p-4 both set padding",
      hint: "keep one: remove p-2 or p-4",
    },
  },
  { code: "    </article>" },
  { code: "  );" },
  { code: "}" },
];

const stylesheet: Line[] = [
  { code: ".center-text {" },
  { code: "  text-align: center;" },
  { code: "  color: #333;" },
  { code: "}" },
  { code: "" },
  { code: ".notice {" },
  {
    code: "  padding: 12px;",
    after: null,
    finding: {
      carets: [[2, 14]],
      kind: "duplicate",
      message: ".notice sets padding: 12px twice",
      hint: "redundant: delete line 7",
      fixed: "removed duplicate padding: 12px",
    },
  },
  { code: "  color: #333;" },
  { code: "  padding: 12px;" },
  { code: "}" },
];

const tone: Record<Kind, string> = { duplicate: "text-panel-error", use: "text-pink" };

function caretRow(carets: Finding["carets"]) {
  return carets.reduce((row, [start, length]) => row.padEnd(start) + "^".repeat(length), "");
}

function Note({ finding, fixed }: { finding: Finding; fixed: boolean }) {
  if (fixed && finding.fixed) {
    return <p className="sticky left-0 mb-2 w-fit pl-12 text-panel-fix">fixed: {finding.fixed}</p>;
  }
  return (
    <>
      <div aria-hidden className={`pl-12 leading-none whitespace-pre ${tone[finding.kind]}`}>{caretRow(finding.carets)}</div>
      <div className="sticky left-0 mb-3 w-fit max-w-[calc(100vw-2.5rem)] pr-4 pl-12">
        <p className={tone[finding.kind]}>{finding.message}</p>
        <p className="text-panel-fix">{finding.hint}</p>
      </div>
    </>
  );
}

const languageNames: Record<Language, string> = { tsx: "TypeScript JSX", css: "CSS" };

function Code({ code, language }: { code: string; language: Language }) {
  return (
    <code className="font-mono">
      {highlight(code || " ", language).map(({ text, color }, i) => <span key={i} className={color}>{text}</span>)}
    </code>
  );
}

function countProblems(lines: Line[], fixed: boolean) {
  return lines.filter(({ finding }) => finding && !(fixed && finding.fixed)).length;
}

function File({ name, language, lines, fixed }: { name: string; language: Language; lines: Line[]; fixed: boolean }) {
  const problems = countProblems(lines, fixed);
  return (
    <div className="pop-panel flex min-w-0 flex-col bg-panel text-panel-text">
      <div className="flex bg-panel-bar">
        <p className="border-t-2 border-pink bg-panel px-4 py-2">{name}</p>
      </div>
      <div className="grow overflow-x-auto py-3" tabIndex={0} role="group" aria-label={`${name} with tidy's findings`}>
        <div className="w-max min-w-full">
          {lines.map((line, i) => {
            const code = fixed && line.after !== undefined ? line.after : line.code;
            return (
              <div key={i}>
                {code !== null && (
                  <div className="flex whitespace-pre">
                    <span aria-hidden className="w-12 shrink-0 pr-4 text-right text-panel-dim select-none">{i + 1}</span>
                    <Code code={code} language={language} />
                  </div>
                )}
                {line.finding && <Note finding={line.finding} fixed={fixed} />}
              </div>
            );
          })}
        </div>
      </div>
      <div className="flex justify-between gap-4 bg-panel-bar px-4 py-1">
        <p className={problems ? "text-panel-error" : "text-panel-fix"}>
          {problems === 1 ? "1 problem" : `${problems || "No"} problems`}
        </p>
        <p className="text-panel-dim">{languageNames[language]}</p>
      </div>
    </div>
  );
}

export function Demo() {
  const [fixed, setFixed] = useState(false);
  return (
    <div className="font-mono text-code">
      <div className="grid gap-8 lg:grid-cols-[minmax(0,1.75fr)_minmax(0,1fr)]">
        <File name="Card.tsx" language="tsx" lines={card} fixed={fixed} />
        <File name="app.css" language="css" lines={stylesheet} fixed={fixed} />
      </div>
      <div className="flex flex-wrap items-center gap-x-6 gap-y-3 pt-8">
        <button
          type="button"
          onClick={() => setFixed(!fixed)}
          className="min-h-11 cursor-pointer border-2 border-ink bg-pink px-5 font-bold text-ink transition-colors duration-200 hover:bg-ink hover:text-pink dark:hover:border-pink"
        >
          {fixed ? "Undo" : "Run tidy"}
        </button>
        <p aria-live="polite" className="text-text">
          {fixed ? "2 fixed. 2 left, because those need your decision." : "4 errors in 2 files. 2 are safe to fix automatically."}
        </p>
      </div>
    </div>
  );
}
