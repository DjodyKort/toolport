import { describe, it } from "vitest";
import { createCtlWorld } from "./ctlWorld";
import { goldenChecks } from "./goldens";

const READ = {
  into: [
    "defaultAccess",
    "accessSets",
    "clients",
    "folders",
    "servers",
    "findings",
    "accessRows",
  ],
};

describe("the reach fixture world", () => {
  it("test01_the_report_has_the_keys_of_the_rust_goldens", () => {
    const check = goldenChecks(READ);
    const world = createCtlWorld({
      accessSets: ["local", "work"],
      reach: {
        clients: [{ id: "claude-code", name: "Claude Code", set: "work" }],
        folders: [{ path: "/Users/example/work/proj", set: "local" }],
      },
    });
    check.keys("client-reach.folder-outranks", world.run(["client", "reach"]));
    check.keys(
      "client-reach.one-client",
      world.run(["client", "reach", "--client", "claude-code"]),
    );
    check.keys(
      "client-reach.one-server",
      world.run(["client", "reach", "--server", "GitHub"]),
    );
    check.done();
  });

  it("test02_an_unknown_client_or_server_fails_with_the_error_code_of_the_rust_goldens", () => {
    const check = goldenChecks(READ);
    const world = createCtlWorld({});
    check.error(
      "client-reach.unknown-client",
      world.run(["client", "reach", "--client", "nope"]),
    );
    check.error(
      "client-reach.unknown-server",
      world.run(["client", "reach", "--server", "nope"]),
    );
    check.done();
  });
});
