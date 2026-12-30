/** 验证项目固定封存物与第三方登记，公共扫描规则由原样上游测试覆盖。 */
import assert from "node:assert/strict";
import { cpSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { afterEach, beforeEach, test } from "node:test";
import { fileURLToPath } from "node:url";

import {
  DEFAULT_HARD_LINE_LIMIT,
  FRONTEND_HARD_LINE_LIMIT,
  RUST_HARD_LINE_LIMIT,
} from "../../tools/desktop/checks/check_file_line_limits.mjs";
import { inspectRepository } from "./check_project_line_limits.mjs";

let root;

/** 在隔离临时仓库执行夹具命令并收集实际状态，不访问用户 Git 配置。 */
function run(command, args, options = {}) { return spawnSync(command, args, { encoding: "utf8", ...options }); }

/** 只向当前夹具写入指定路径及必要父目录，返回真实文件路径。 */
function write(relative, payload) {
  const target = path.join(root, relative);
  mkdirSync(path.dirname(target), { recursive: true });
  writeFileSync(target, payload);
  return target;
}

beforeEach(() => {
  root = mkdtempSync(path.join(tmpdir(), "afh-line-limits-"));
  assert.equal(run("git", ["init", "--quiet", "--initial-branch=main", "."], { cwd: root }).status, 0);
});

afterEach(() => rmSync(root, { recursive: true, force: true }));

test("central Harness inventory is checked separately from member scripts", () => {
  const directory = ".harness/projects/loki_metris_desktop/bifang";
  write("workspace.json", JSON.stringify({
    repository: "monorepo", projects: [{ directory: "app", id: "loki_metris_desktop", stateDirectory: path.posix.dirname(directory) }],
  }));
  write(".harness/run-workspace.mjs", "");
  cpSync(fileURLToPath(new URL("../../" + directory, import.meta.url)), path.join(root, directory), { recursive: true });
  const managed = directory + "/skills/bifang-git-release/scripts/repository.mjs";
  const member = path.join(root, "app");
  const extra = "scripts/custom.mjs";
  write("app/" + extra, "x\n".repeat(FRONTEND_HARD_LINE_LIMIT + 1));
  const clean = inspectRepository(member);
  assert.deepEqual(clean.errors, []);
  assert.deepEqual(clean.violations.map(item => item.path), [extra]);
  write(managed, "y\n".repeat(FRONTEND_HARD_LINE_LIMIT + 1));
  const edited = inspectRepository(member);
  assert.ok(edited.errors.some(error => error.includes(path.join(root, managed))));
  assert.deepEqual(edited.violations.map(item => item.path), [extra]);
});

test("unsupported source folders receive no blanket line-count exemption", () => {
  write("Cargo.lock", "generated\n".repeat(DEFAULT_HARD_LINE_LIMIT + 1));
  write("reports/index.html", "html\n".repeat(FRONTEND_HARD_LINE_LIMIT + 1));
  write("vendor/src/lib.rs", "rust\n".repeat(RUST_HARD_LINE_LIMIT + 1));
  write("unknown.dat", Buffer.from([0xff, 0xfe]));
  const report = inspectRepository(root);
  assert.equal(report.ok, false);
  assert.deepEqual(report.excludedGeneratedFiles, ["Cargo.lock"]);
  assert.deepEqual(report.violations.map(item => item.path).sort(), ["reports/index.html", "vendor/src/lib.rs"]);
  assert.ok(report.errors.some(error => error.includes("UTF-8")));
});
