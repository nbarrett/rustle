import { spawnSync } from "node:child_process";
import { writeFileSync } from "node:fs";

interface ReleaseCommit {
  sha: string;
  date: string;
  subject: string;
  body: string;
}

const FIELD_SEPARATOR = "\x1f";
const RECORD_SEPARATOR = "\x1e";

function gitOutput(args: string[]): string | undefined {
  const result = spawnSync("git", args, { encoding: "utf8", maxBuffer: 16 * 1024 * 1024 });
  return result.status === 0 ? result.stdout.trim() : undefined;
}

function releaseTipFor(tag: string): string {
  return gitOutput(["rev-parse", "--verify", "--quiet", `${tag}^{commit}`]) ? tag : "HEAD";
}

function previousTagBefore(tip: string): string | undefined {
  return gitOutput(["describe", "--tags", "--abbrev=0", "--match", "v*", `${tip}^`]);
}

function commitsBetween(previousTag: string | undefined, tip: string): ReleaseCommit[] {
  const range = previousTag ? `${previousTag}..${tip}` : tip;
  const log = gitOutput([
    "log",
    "--no-merges",
    `--pretty=format:%H${FIELD_SEPARATOR}%aI${FIELD_SEPARATOR}%s${FIELD_SEPARATOR}%b${RECORD_SEPARATOR}`,
    range,
  ]) ?? "";
  return log
    .split(RECORD_SEPARATOR)
    .map((record) => record.replace(/^\n+/, ""))
    .filter((record) => record.trim().length > 0)
    .map((record) => {
      const [sha = "", date = "", subject = "", ...body] = record.split(FIELD_SEPARATOR);
      return { sha, date, subject, body: body.join(FIELD_SEPARATOR).trim() };
    });
}

function dayMonthYear(isoDate: string): string {
  return new Date(isoDate).toLocaleDateString("en-GB", { day: "numeric", month: "short", year: "numeric" });
}

function bodyIndentedUnderItsBullet(body: string): string {
  return body
    .split("\n")
    .map((line) => (line.trim().length > 0 ? `  ${line}` : ""))
    .join("\n");
}

function markdownForCommit(commit: ReleaseCommit, repository: string): string {
  const shortSha = commit.sha.slice(0, 7);
  const heading = `- [\`${shortSha}\`](https://github.com/${repository}/commit/${commit.sha}) **${commit.subject}** · ${dayMonthYear(commit.date)}`;
  return commit.body ? `${heading}\n\n${bodyIndentedUnderItsBullet(commit.body)}` : heading;
}

function releaseNotesMarkdown(tag: string, repository: string): string {
  const tip = releaseTipFor(tag);
  const previousTag = previousTagBefore(tip);
  const commits = commitsBetween(previousTag, tip);
  const changes = commits.length > 0
    ? commits.map((commit) => markdownForCommit(commit, repository)).join("\n\n")
    : "No changes since the previous release.";
  const comparison = previousTag
    ? `\n\n**Full changelog**: https://github.com/${repository}/compare/${previousTag}...${tag}`
    : "";
  return `## What's changed\n\n${changes}${comparison}\n`;
}

const [tag, repository, outputPath] = process.argv.slice(2);
if (!tag || !repository || !outputPath) {
  console.error("Usage: node tools/write-release-notes.ts <tag> <owner/repo> <output.md>");
  process.exit(1);
}
writeFileSync(outputPath, releaseNotesMarkdown(tag, repository));
console.log(`Wrote release notes for ${tag} to ${outputPath}`);
