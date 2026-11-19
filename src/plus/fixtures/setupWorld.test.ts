import { describe, it } from "vitest";
import { createSetupWorld } from "./setupWorld";
import { goldenChecks } from "./goldens";

const READ = { into: ["parts", "blockers", "carry", "open", "rows", "summary"] };

describe("the setup fixture world", () => {
  it("test01_the_reads_have_the_keys_of_the_rust_goldens", () => {
    const world = createSetupWorld();
    const check = goldenChecks(READ);
    check.keys("setup-parts", world.run(["setup", "parts"]));
    check.keys("setup-check", world.run(["setup", "check"]));
    check.keys("setup-check.ticked", world.run(["setup", "check", "--tick", "keys"]));
    check.done();
  });

  it("test02_export_restore_and_undo_have_the_keys_of_the_rust_goldens", () => {
    const world = createSetupWorld();
    const check = goldenChecks(READ);
    const out = ["--out", "/x/out", "--roots", "/x/code"];
    check.keys(
      "setup-export.preview",
      world.run(["setup", "export", ...out, "--dry-run"]),
    );
    check.keys("setup-export.apply", world.run(["setup", "export", ...out]));
    check.keys("setup-restore.plan", world.run(["setup", "restore", "/x/out/setup.zip"]));
    check.error("setup-undo.nothing", world.run(["setup", "undo"]));
    check.done();
  });
});
