import { describe, it } from "vitest";
import { createSyncWorld } from "./syncWorld";
import { goldenChecks } from "./goldens";

const READ = {
  into: [
    "parts",
    "machines",
    "schedule",
    "lastSync",
    "rows",
    "summary",
    "remote",
    "mine",
    "others",
  ],
};

describe("the sync fixture world", () => {
  it("test01_the_status_and_the_setup_have_the_keys_of_the_rust_goldens", () => {
    const check = goldenChecks(READ);
    const world = createSyncWorld({ configured: false });
    check.keys("sync-status.unconfigured", world.run(["sync", "status"]));
    check.keys(
      "sync-setup.preview",
      world.run(["sync", "setup", "--folder", "/x/shared", "--dry-run"]),
    );
    check.keys(
      "sync-setup.folder",
      world.run(
        ["sync", "setup", "--folder", "/x/shared", "--passphrase-stdin"],
        "x".repeat(12),
      ),
    );
    check.keys("sync-setup.configured", world.run(["sync", "status"]));
    check.done();
  });

  it("test02_plan_pull_and_push_have_the_keys_of_the_rust_goldens", () => {
    const check = goldenChecks(READ);
    const world = createSyncWorld();
    check.keys("sync-plan.plan", world.run(["sync", "plan"]));
    check.keys("sync-pull.plan", world.run(["sync", "pull"]));
    check.keys("sync-push.preview", world.run(["sync", "push", "--dry-run"]));
    check.keys("sync-push.push", world.run(["sync", "push"]));
    const empty = createSyncWorld({ remote: "empty" });
    check.keys("sync-plan.empty-remote", empty.run(["sync", "plan"]));
    check.keys("sync-repos.compared", world.run(["sync", "repos"]));
    check.done();
  });

  it("test03_an_apply_and_an_undo_answer_like_the_rust_goldens", () => {
    const check = goldenChecks(READ);
    const world = createSyncWorld();
    check.keys(
      "sync-pull.unattended",
      createSyncWorld({ remote: "same" }).run(["sync", "pull", "--unattended"]),
    );
    check.error("sync-undo.nothing", world.run(["sync", "undo"]));
    check.error("sync-pull.no-plan", world.run(["sync", "pull", "--apply"]));
    check.done();
  });
});
