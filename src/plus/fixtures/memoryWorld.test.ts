import { describe, it } from "vitest";
import { FIXTURE_FOLDER } from "./contextWorld";
import { createMemoryWorld } from "./memoryWorld";
import { goldenChecks } from "./goldens";

const cwd = ["--cwd", FIXTURE_FOLDER];
/** The parts of an answer the screens read: the plan, what it did, the rows and their totals. */
const READ = {
  into: [
    "plan",
    "plan.steps",
    "result",
    "files",
    "sessions",
    "totals",
    "directory",
    "retention",
  ],
};

type World = ReturnType<typeof createMemoryWorld>;
const ask = (world: World, ...argv: string[]) => world.run(argv);

describe("the memory and sessions fixture world", () => {
  it("test01_the_reads_have_the_keys_of_the_rust_goldens", () => {
    const check = goldenChecks(READ);
    const world = createMemoryWorld();
    check.keys("memory-ls.folder", ask(world, "memory", "ls", ...cwd));
    check.keys("memory-status.folder", ask(world, "memory", "status", ...cwd));
    check.keys("memory-overview.all", ask(world, "memory", "overview", "--all"));
    check.keys("sessions-ls.folder", ask(world, "sessions", "ls", ...cwd));
    check.keys("sessions-retention.current", ask(world, "sessions", "retention"));
    check.done();
  });

  it("test02_the_memory_writes_have_the_keys_of_the_rust_goldens", () => {
    const check = goldenChecks(READ);
    const world = createMemoryWorld();
    check.keys(
      "memory-set.preview",
      ask(world, "memory", "set", "off", ...cwd, "--dry-run"),
    );
    check.keys("memory-set.apply", ask(world, "memory", "set", "off", ...cwd));
    check.keys(
      "memory-set.global-preview",
      ask(world, "memory", "set", "off", "--global", "--dry-run"),
    );
    check.keys("memory-clear.plan", ask(world, "memory", "clear", ...cwd, "--dry-run"));
    check.keys("memory-clear.apply", ask(world, "memory", "clear", ...cwd));
    check.keys("memory-undo.preview", ask(world, "memory", "undo", ...cwd, "--dry-run"));
    check.keys("memory-undo.apply", ask(world, "memory", "undo", ...cwd));
    check.done();
  });

  it("test03_the_session_writes_have_the_keys_of_the_rust_goldens", () => {
    const check = goldenChecks(READ);
    const world = createMemoryWorld();
    const older = ["--older-than", "7"];
    check.keys(
      "sessions-clear.plan",
      ask(world, "sessions", "clear", ...cwd, ...older, "--dry-run"),
    );
    check.keys(
      "sessions-clear.archive",
      ask(world, "sessions", "clear", ...cwd, ...older, "--to", "archive"),
    );
    check.keys(
      "sessions-clear.trash",
      ask(world, "sessions", "clear", ...cwd, "--ids", "sess-new"),
    );
    check.keys(
      "sessions-undo.preview",
      ask(world, "sessions", "undo", ...cwd, "--dry-run"),
    );
    const listed = ask(world, "sessions", "ls", ...cwd).data as {
      archive: Array<{ id: string }>;
    };
    const archived = listed.archive[0].id;
    check.keys(
      "sessions-restore.preview",
      ask(world, "sessions", "restore", archived, "--dry-run"),
    );
    check.keys("sessions-restore.apply", ask(world, "sessions", "restore", archived));
    check.done();
  });

  it("test04_what_cannot_be_done_fails_with_the_error_code_of_the_rust_goldens", () => {
    const check = goldenChecks(READ);
    const world = createMemoryWorld();
    check.error("memory-undo.nothing", ask(world, "memory", "undo", ...cwd));
    check.error("sessions-undo.nothing", world.run(["sessions", "undo", ...cwd]));
    check.error(
      "sessions-restore.unknown",
      world.run(["sessions", "restore", "archive-nope"]),
    );
    check.error(
      "memory-clear.forever-unconfirmed",
      world.run(["memory", "clear", ...cwd, "--forever"]),
    );
    check.done();
  });
});
