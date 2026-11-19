import { describe, it } from "vitest";
import { createCtlWorld } from "./ctlWorld";
import { goldenChecks } from "./goldens";

const READ = { into: ["entries", "plan", "plan.steps", "result"] };
const CLIENT = ["--client", "claude-code"];

const world = (state: "ok" | "stale" = "ok") =>
  createCtlWorld({
    direct: {
      entries: [{ client: "claude-code", entry: "GitHub", server: "fixture-0", state }],
    },
  });

describe("the direct entries fixture world", () => {
  it("test01_the_list_has_the_keys_of_the_rust_goldens", () => {
    const check = goldenChecks(READ);
    const w = world("stale");
    check.keys("client-direct-ls.entries", w.run(["client", "direct", "ls"]), {
      optional: ["action"],
    });
    check.keys(
      "client-direct-ls.one-client",
      w.run(["client", "direct", "ls", ...CLIENT]),
      { optional: ["action"] },
    );
    check.done();
  });

  it("test02_adding_and_removing_have_the_keys_of_the_rust_goldens", () => {
    const check = goldenChecks(READ);
    const w = createCtlWorld({});
    check.keys(
      "client-direct-add.plan",
      w.run(["client", "direct", "add", "github", ...CLIENT, "--dry-run"]),
    );
    check.keys(
      "client-direct-add.apply",
      w.run(["client", "direct", "add", "github", ...CLIENT]),
    );
    check.keys(
      "client-direct-add.unchanged",
      w.run(["client", "direct", "add", "github", ...CLIENT]),
    );
    check.keys(
      "client-direct-rm.plan",
      w.run(["client", "direct", "rm", "github", ...CLIENT, "--dry-run"]),
    );
    check.keys(
      "client-direct-rm.apply",
      w.run(["client", "direct", "rm", "github", ...CLIENT]),
    );
    check.keys(
      "client-direct-rm.absent",
      w.run(["client", "direct", "rm", "github", ...CLIENT]),
    );
    check.done();
  });

  it("test03_the_refusals_carry_the_error_codes_of_the_rust_goldens", () => {
    const check = goldenChecks(READ);
    const w = createCtlWorld({});
    check.error(
      "client-direct-ls.unknown-client",
      w.run(["client", "direct", "ls", "--client", "no-such-client"]),
    );
    check.error(
      "client-direct-add.unknown-server",
      w.run(["client", "direct", "add", "nope", ...CLIENT, "--dry-run"]),
    );
    check.error(
      "client-direct-add.unknown-client",
      w.run([
        "client",
        "direct",
        "add",
        "github",
        "--client",
        "no-such-client",
        "--dry-run",
      ]),
    );
    check.error("client-direct-add.usage", w.run(["client", "direct", "add", "github"]));
    check.done();
  });
});
