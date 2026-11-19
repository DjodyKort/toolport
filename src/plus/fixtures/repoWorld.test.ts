import { describe, it } from "vitest";
import { createCtlWorld } from "./ctlWorld";
import { goldenChecks } from "./goldens";
import { fixtureServers } from "./serverWorld";

const READ = {
  into: ["repos", "plan", "plan.build", "plan.commits", "plan.files", "build", "restart"],
  optional: ["url", "remote"],
};

const BEHIND = {
  behind: 1,
  commits: [{ id: "fab65b24", subject: "Add the search tool" }],
  files: [{ status: "A", path: "tools.js" }],
  other: { machine: "laptop", branch: "feature", head: "77aa11bb22cc" },
};

const world = () => {
  const servers = fixtureServers();
  servers[0].name = "gamma";
  return createCtlWorld({ servers: { servers, repos: { "fixture-0": BEHIND } } });
};
const repo = (...argv: string[]) => ["server", "repo", ...argv];

describe("the server repository fixture world", () => {
  it("test01_the_status_and_the_check_have_the_keys_of_the_rust_goldens", () => {
    const check = goldenChecks(READ);
    const w = world();
    check.keys("server-repo-status.behind", w.run(repo("status")));
    check.keys("server-repo-status.one", w.run(repo("status", "gamma")));
    check.keys("server-repo-check.fetched", w.run(repo("check")));
    check.done();
  });

  it("test02_the_plans_have_the_keys_of_the_rust_goldens", () => {
    const check = goldenChecks(READ);
    const w = world();
    check.keys(
      "server-repo-update.plan",
      w.run(repo("update", "gamma", "--dry-run", "--wait", "1")),
    );
    check.keys(
      "server-repo-switch.plan",
      w.run(repo("switch", "gamma", "--dry-run", "--fetch")),
    );
    check.done();
  });

  it("test03_an_update_and_an_undo_have_the_keys_of_the_rust_goldens", () => {
    const check = goldenChecks(READ);
    const w = world();
    check.keys(
      "server-repo-update.update",
      w.run(repo("update", "gamma", "--build", "echo built", "--no-restart")),
    );
    check.keys("server-repo-undo.preview", w.run(repo("undo", "gamma", "--dry-run")));
    check.keys("server-repo-undo.undo", w.run(repo("undo", "gamma", "--no-restart")));
    check.done();
  });

  it("test04_the_refusals_carry_the_error_codes_of_the_rust_goldens", () => {
    const check = goldenChecks(READ);
    const w = world();
    check.error("server-repo-status.unknown", w.run(repo("status", "ghost")));
    check.error("server-repo-update.unknown", w.run(repo("update", "ghost")));
    check.error("server-repo-switch.unknown", w.run(repo("switch", "ghost")));
    check.error("server-repo-update.usage", w.run(repo("update")));
    check.error(
      "server-repo-update.conflicting_restart",
      w.run(repo("update", "gamma", "--restart-now", "--no-restart")),
    );
    check.error(
      "server-repo-undo.nothing",
      createCtlWorld({}).run(repo("undo", "gamma")),
    );
    check.done();
  });
});
