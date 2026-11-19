import { describe, it } from "vitest";
import { createCtlWorld } from "./ctlWorld";
import { goldenChecks } from "./goldens";
import { SELECT_SOURCE } from "./selectWorld";
import type { SelectScenario } from "./selectWorld";

/** `hooks` is a map keyed by hook id, so it is not descended into. */
const READ = {
  into: [
    "items",
    "offer",
    "policy",
    "plan",
    "result",
    "changes",
    "history",
    "rules",
    "slice",
  ],
  optional: ["error"],
};

const select = (...argv: string[]) => ["library", "select", ...argv];
const world = (scenario: SelectScenario = "chosen") =>
  createCtlWorld({ library: { select: scenario } });

describe("the selective loading fixture world", () => {
  it("test01_the_list_and_the_items_have_the_keys_of_the_rust_goldens", () => {
    const check = goldenChecks(READ);
    const w = world();
    check.keys("library-select-ls.listed", w.run(select("ls")));
    check.keys("library-select-ls.items", w.run(select("ls", SELECT_SOURCE)));
    check.done();
  });

  it("test02_the_plan_and_the_apply_have_the_keys_of_the_rust_goldens", () => {
    const check = goldenChecks(READ);
    const w = world("update");
    const plan = w.run(select("plan", SELECT_SOURCE));
    check.keys("library-select-plan.plan", plan);
    check.keys(
      "library-select-plan.local",
      w.run(select("plan", SELECT_SOURCE, "--no-fetch")),
    );
    const hash = (plan.data as { planHash: string }).planHash;
    check.keys(
      "library-select-apply.apply",
      w.run(select("apply", SELECT_SOURCE, "--plan-hash", hash)),
    );
    check.keys("library-select-undo.undo", w.run(select("undo", SELECT_SOURCE)));
    check.done();
  });

  it("test03_set_and_check_have_the_keys_of_the_rust_goldens", () => {
    const check = goldenChecks(READ);
    const w = world();
    check.keys(
      "library-select-set.preview",
      w.run(select("set", SELECT_SOURCE, "--on", "code-review", "--dry-run")),
    );
    check.keys(
      "library-select-set.off",
      w.run(select("set", SELECT_SOURCE, "--off", "deploy")),
    );
    check.keys(
      "library-select-check.deepen",
      w.run(select("check", SELECT_SOURCE, "--deepen")),
    );
    check.done();
  });

  it("test04_the_refusals_carry_the_error_codes_of_the_rust_goldens", () => {
    const check = goldenChecks(READ);
    const w = world();
    check.error("library-select-ls.unknown", w.run(select("ls", "nope")));
    check.error("library-select-set.unknown", w.run(select("set", "nope", "--on", "x")));
    check.error(
      "library-select-set.unknown_item",
      w.run(select("set", SELECT_SOURCE, "--on", "nope")),
    );
    check.error("library-select-set.usage", w.run(select("set", SELECT_SOURCE)));
    check.error(
      "library-select-apply.stale_plan",
      w.run(select("apply", SELECT_SOURCE, "--plan-hash", "sha256:0000000000000000")),
    );
    check.error("library-select-check.unknown", w.run(select("check", "picks")));
    check.done();
  });
});
