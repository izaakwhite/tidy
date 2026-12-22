import { execFile } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const [binArg, workArg, ...only] = process.argv.slice(2);
if (!binArg || !workArg) {
  console.error("usage: node tools/corpus/run.mjs <tidy-binary> <work-dir> [repo...]");
  process.exit(2);
}
const bin = resolve(binArg);
const work = resolve(workArg);
const here = dirname(fileURLToPath(import.meta.url));
const repos = Object.entries(JSON.parse(readFileSync(join(here, "repos.json"), "utf8"))).filter(
  ([name]) => only.length === 0 || only.includes(name),
);

const exec = (cmd, args, cwd, timeout = 120000) =>
  new Promise((done) => {
    execFile(cmd, args, { cwd, timeout, maxBuffer: 1 << 28 }, (error, stdout, stderr) =>
      done({ code: error ? (typeof error.code === "number" ? error.code : -1) : 0, stdout, stderr }),
    );
  });

const git = async (cwd, ...args) => {
  const result = await exec("git", ["-c", "core.longpaths=true", "-c", "core.autocrlf=false", ...args], cwd);
  if (result.code !== 0) throw new Error(`git ${args.join(" ")}: ${result.stderr.trim()}`);
  return result.stdout;
};

const STYLESHEET = /\.(css|pcss|postcss|scss|less|styl|stylus)$/i;
const count = (text, chars) => [...chars].map((c) => text.split(c).length - 1).join(",");
const words = (text) => [...new Set(text.split(/[\s"'`;]+/).filter(Boolean))].sort().join("\n");

const fixProblem = (file, before, after) => {
  const structure = STYLESHEET.test(file) ? "{}" : "<>(){}[]+?$=\"'`";
  if (count(before, structure) !== count(after, structure)) return "structural characters changed";
  if (words(before) !== words(after)) return "a word disappeared entirely";
  if (after.length >= before.length) return "file did not shrink";
  return null;
};

const summaryField = (output, field) => Number(output.match(new RegExp(`${field}=([\\d.]+)`))?.[1] ?? 0);

const check = async ([name, url]) => {
  const dir = join(work, "repos", name);
  const out = join(work, "results", name);
  mkdirSync(out, { recursive: true });
  if (!existsSync(join(dir, ".git"))) await git(work, "clone", "-q", "--depth", "1", url, dir);
  await git(dir, "reset", "-q", "--hard");
  const problems = [];

  const started = Date.now();
  const dry = await exec(bin, ["-n", "-a"], dir);
  const ms = Date.now() - started;
  writeFileSync(join(out, "findings.txt"), dry.stdout + dry.stderr);
  if (![0, 1].includes(dry.code)) problems.push(`dry run exited ${dry.code}: ${dry.stderr.trim().slice(0, 200)}`);
  if (await git(dir, "status", "--porcelain")) problems.push("dry run changed files");

  const fixed = await exec(bin, ["-a"], dir);
  if (![0, 1].includes(fixed.code)) problems.push(`fix run exited ${fixed.code}`);
  const applied = summaryField(fixed.stdout, "applied");
  writeFileSync(join(out, "fixes.diff"), await git(dir, "diff", "-U1"));
  const changed = (await git(dir, "diff", "--name-only", "-z")).split("\0").filter(Boolean);
  for (const file of changed) {
    const problem = fixProblem(file, await git(dir, "show", `HEAD:${file}`), readFileSync(join(dir, file), "utf8"));
    if (problem) problems.push(`${file}: ${problem}`);
  }
  const again = await exec(bin, ["-a"], dir);
  if (summaryField(again.stdout, "applied") !== 0) problems.push("second run applied more fixes");
  await git(dir, "reset", "-q", "--hard");

  const checks = {};
  for (const [, kind] of dry.stdout.matchAll(/^(?:ERROR|WARN) (\S+)/gm)) checks[kind] = (checks[kind] ?? 0) + 1;
  return { name, files: summaryField(dry.stdout, "files"), ms, applied, changed: changed.length, checks, problems };
};

mkdirSync(join(work, "repos"), { recursive: true });
const results = await Promise.all(
  repos.map((repo) => check(repo).catch((error) => ({ name: repo[0], checks: {}, problems: [error.message] }))),
);
writeFileSync(join(work, "results", "summary.json"), JSON.stringify(results, null, 2));
for (const r of results) {
  console.log(`${r.name}: files=${r.files} ms=${r.ms} applied=${r.applied} ${JSON.stringify(r.checks)}`);
  for (const p of r.problems) console.log(`  PROBLEM ${p}`);
}
process.exit(results.some((r) => r.problems.length > 0) ? 1 : 0);
