import { describe, it } from "vitest";
import { createAttentionWorld } from "./attentionWorld";
import { goldenChecks } from "./goldens";

const ROW = { optional: ["since", "skip", "command", "until"] };

const world = () => createAttentionWorld({ scenario: "busy", permission: "allowed" });
const run = (w: ReturnType<typeof world>, ...argv: string[]) =>
  w.run(["attention", ...argv]);

describe("the attention fixture world", () => {
  it("test01_the_list_and_the_settings_have_the_keys_of_the_rust_goldens", () => {
    const w = world();
    const check = goldenChecks();
    check.keys("attention-ls.busy", run(w, "ls"), ROW);
    check.keys("attention-settings.defaults", run(w, "settings"));
    check.done();
  });

  it("test02_hiding_a_row_answers_with_the_keys_of_the_rust_goldens", () => {
    const w = world();
    const check = goldenChecks();
    const id = "tasks:failed:nightly-sync";
    check.keys("attention-snooze.preview", run(w, "snooze", id, "--dry-run"));
    check.keys("attention-dismiss.dismiss", run(w, "dismiss", id));
    check.keys("attention-dismiss.hidden", run(w, "ls", "--hidden"), ROW);
    check.keys("attention-restore.restore", run(w, "restore", id));
    check.keys("attention-undo.undo", run(w, "undo"));
    check.keys(
      "attention-skip.skip",
      createAttentionWorld({ scenario: "updates" }).run([
        "attention",
        "skip",
        "updates:tap:acme-skills:1a2b3c4d>5e6f7a8b",
      ]),
    );
    check.done();
  });

  it("test03_the_switches_and_the_check_answer_with_the_keys_of_the_rust_goldens", () => {
    const w = world();
    const check = goldenChecks();
    check.keys("attention-set.check_off", run(w, "set", "check.updates", "off"));
    check.keys("attention-set.notify_on", run(w, "set", "notify", "on"));
    check.keys("attention-set.stale_days", run(w, "set", "stale-days", "14"));
    check.keys("attention-check.one_tap", run(w, "check"));
    check.done();
  });

  it("test04_the_test_notification_says_what_the_system_allowed_like_the_rust_goldens", () => {
    const check = goldenChecks();
    const shown = ["sent", "channel", "permission", "confirmed", "note"];
    const unknown = createAttentionWorld({ scenario: "busy", permission: "unknown" });
    check.keys("attention-notify.sent_unknown", run(unknown, "notify", "--test"));
    check.same("attention-notify.sent_unknown", run(unknown, "notify", "--test"), shown);
    const allowed = createAttentionWorld({ scenario: "busy", permission: "allowed" });
    check.keys("attention-notify.sent_allowed", run(allowed, "notify", "--test"));
    check.same("attention-notify.sent_allowed", run(allowed, "notify", "--test"), shown);
    const blocked = createAttentionWorld({ scenario: "busy", permission: "blocked" });
    check.failure("attention-notify.blocked", run(blocked, "notify", "--test"));
    check.keys(
      "attention-notify.settings_opened",
      run(allowed, "notify", "--open-settings"),
    );
    check.done();
  });

  it("test05_the_refusals_carry_the_error_codes_of_the_rust_goldens", () => {
    const w = world();
    const check = goldenChecks();
    check.error("attention-snooze.unknown_row", run(w, "snooze", "nope"));
    check.error("attention-restore.not_hidden", run(w, "restore", "x"));
    check.error("attention-undo.nothing", run(w, "undo"));
    check.error(
      "attention-dismiss.needs_you",
      run(w, "dismiss", "credentials:secret:alpha-api"),
    );
    check.error("attention-set.stale_days_range", run(w, "set", "stale-days", "0"));
    check.error("attention-set.unknown", run(w, "set", "check.nothing", "on"));
    check.done();
  });
});
