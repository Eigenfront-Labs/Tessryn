import { readFileSync } from "node:fs";
import path from "node:path";

// The roadmap's single source of truth lives at the repository root, so a framework
// change and its status update land in the same pull request. tools/check-roadmap.mjs
// validates the same shape in CI.
const STATUS_FILE = path.join(process.cwd(), "..", "status", "roadmap.json");

export type ReleaseStatus = "planned" | "in-progress" | "done";
export type GateStatus = "not-run" | "blocked" | "fail" | "pass";
export type PackageStatus = "not-started" | "in-progress" | "done";

export interface Release {
  id: string;
  version: string;
  label: string;
  title: string;
  range: string;
  scope: string;
  gate: string;
  status: ReleaseStatus;
}

export interface Gate {
  id: string;
  area: string;
  evidence_required: string;
  status: GateStatus;
  evidence: string[];
}

export interface WorkPackage {
  id: string;
  name: string;
  status: PackageStatus;
  note?: string;
}

export interface ChangelogEntry {
  date: string;
  summary: string;
  packages: string[];
}

export interface Roadmap {
  schema_version: 1;
  updated: string;
  current_release: string;
  summary: string;
  releases: Release[];
  gates: Gate[];
  work_packages: WorkPackage[];
  changelog: ChangelogEntry[];
}

export interface Status extends Roadmap {
  current: Release;
  currentIndex: number;
}

export function getStatus(): Status {
  const status = JSON.parse(readFileSync(STATUS_FILE, "utf8")) as Roadmap;
  const current = status.releases.find((r) => r.id === status.current_release);
  if (!current) throw new Error(`status/roadmap.json: unknown current_release "${status.current_release}"`);
  return { ...status, current, currentIndex: status.releases.indexOf(current) };
}
