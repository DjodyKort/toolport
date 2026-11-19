import { describe, it } from "vitest";
import { createCtlWorld } from "./ctlWorld";
import { goldenChecks } from "./goldens";

const READ = {
  optional: ["problems", "diff", "keys"],
  into: ["profiles", "plan", "plan.steps", "result", "profile", "folderWarnings", "keys"],
};
const LP = ["context", "launch-profile"];

const world = () =>
  createCtlWorld({
    accessSets: ["local", "work"],
    launchProfiles: {
      profiles: [{ name: "bare", set: "work" }],
      folders: [{ path: "/Users/example/work/proj", set: "local" }],
    },
  });

describe("the launch profile fixture world", () => {
  it("test01_the_list_has_the_keys_of_the_rust_goldens", () => {
    const check = goldenChecks(READ);
    const w = world();
    check.keys("context-launch-profile-ls.ls", w.run([...LP, "ls"]));
    check.keys(
      "context-launch-profile-ls.ls-inside",
      w.run([...LP, "ls", "bare", "--cwd", "/Users/example/work/proj"]),
    );
    check.done();
  });

  it("test02_adding_removing_and_the_policy_have_the_keys_of_the_rust_goldens", () => {
    const check = goldenChecks(READ);
    const w = world();
    check.keys(
      "context-launch-profile-add.plan",
      w.run([...LP, "add", "bare", "--set", "work", "--dry-run"]),
    );
    check.keys(
      "context-launch-profile-add.apply",
      w.run([...LP, "add", "bare", "--set", "work"]),
    );
    check.keys(
      "context-launch-profile-policy.plan",
      w.run([...LP, "policy", "bare", "--cwd", "/Users/example/work/proj", "--dry-run"]),
    );
    check.keys(
      "context-launch-profile-policy.apply",
      w.run([...LP, "policy", "bare", "--cwd", "/Users/example/work/proj"]),
    );
    check.keys(
      "context-launch-profile-rm.plan",
      w.run([...LP, "rm", "bare", "--dry-run"]),
    );
    check.keys("context-launch-profile-rm.apply", w.run([...LP, "rm", "bare"]));
    check.done();
  });

  it("test03_the_refusals_carry_the_error_codes_of_the_rust_goldens", () => {
    const check = goldenChecks(READ);
    const w = world();
    check.error("context-launch-profile-ls.ls-unknown", w.run([...LP, "ls", "nope"]));
    check.error(
      "context-launch-profile-add.unknown-set",
      w.run([...LP, "add", "bare", "--set", "nope", "--dry-run"]),
    );
    check.error("context-launch-profile-add.usage", w.run([...LP, "add"]));
    check.error(
      "context-launch-profile-rm.gone",
      createCtlWorld({}).run([...LP, "rm", "bare"]),
    );
    check.error(
      "context-launch-profile-policy.unknown-profile",
      w.run([...LP, "policy", "nope", "--cwd", "/x"]),
    );
    check.done();
  });
});
