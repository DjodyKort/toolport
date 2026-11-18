import { beforeEach, describe, expect, it, vi } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { resetPlusFixture } from "../fixtures/ipc";
import { guiParity } from "../guiParity";
import { invokeLog, ranArgv } from "../servers/testkit";
import PluginsTab from "./PluginsTab";

vi.mock("@tauri-apps/api/core", async () => {
  const { plusFixtureIpc } = await import("../fixtures/ipc");
  const { invokeLog } = await import("../servers/testkit");
  return {
    invoke: async (command: string, args: Record<string, unknown>) => {
      invokeLog.push({ command, args });
      return plusFixtureIpc(command, args);
    },
  };
});
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn().mockResolvedValue(() => {}) }));
vi.mock("sonner", () => ({
  toast: Object.assign(vi.fn(), { success: vi.fn(), error: vi.fn(), message: vi.fn() }),
}));

const ranExactly = (...argv: string[]) =>
  ranArgv().some(
    (run) => run.length === argv.length && argv.every((a, i) => run[i] === a),
  );

async function askFor(id: string) {
  await userEvent.click(screen.getByRole("button", { name: "Uninstall a plugin…" }));
  await userEvent.type(screen.getByLabelText("Plugin id"), id);
  await userEvent.click(screen.getByRole("button", { name: "Preview" }));
}

beforeEach(() => {
  invokeLog.length = 0;
  vi.clearAllMocks();
  resetPlusFixture();
});

describe("Library screen, Plugins tab", () => {
  it("test00_the_uninstall_action_is_built_and_names_this_file", () => {
    expect(guiParity.actions["library.plugin-uninstall"]).toMatchObject({
      status: "built",
      test: "src/plus/library/PluginsTab.test.tsx",
    });
    for (const [kind, id] of [
      ["commands", "plugins uninstall"],
      ["tools", "plugins_uninstall"],
    ] as const) {
      expect(guiParity[kind][id], id).toMatchObject({
        route: "library",
        action: "library.plugin-uninstall",
        surface: "screen",
      });
    }
  });

  it("test01_the_plan_is_shown_before_anything_is_removed", async () => {
    render(<PluginsTab />);
    await askFor("ecc@ecc");
    const dialog = await screen.findByRole("dialog", { name: "Uninstall ecc@ecc" });
    const plan = await within(dialog).findByRole("list", { name: "Plan" });
    expect(plan).toHaveTextContent("claude plugin uninstall ecc@ecc --scope user");
    expect(plan).toHaveTextContent("goes with it: 2 skills (review, tdd)");
    expect(plan).toHaveTextContent("its cache folder (version 1.2.0) goes");
    expect(plan).toHaveTextContent("its persistent data folder goes too");
    expect(plan).toHaveTextContent("stays: your own skills");
    expect(dialog).toHaveTextContent("sessions that are already running keep");
    expect(ranExactly("plugins", "uninstall", "ecc@ecc")).toBe(true);
    expect(ranArgv().some((argv) => argv.includes("--yes"))).toBe(false);
  });

  it("test02_confirming_runs_the_uninstall_with_yes_and_a_second_try_has_nothing_to_do", async () => {
    render(<PluginsTab />);
    await askFor("ecc@ecc");
    const dialog = await screen.findByRole("dialog", { name: "Uninstall ecc@ecc" });
    await within(dialog).findByRole("list", { name: "Plan" });
    await userEvent.click(
      within(dialog).getByRole("button", { name: "Uninstall plugin" }),
    );
    await waitFor(() =>
      expect(ranExactly("plugins", "uninstall", "ecc@ecc", "--yes")).toBe(true),
    );
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    await askFor("ecc@ecc");
    const again = await screen.findByRole("dialog", { name: "Uninstall ecc@ecc" });
    expect(await within(again).findByRole("alert")).toHaveTextContent(
      "Nothing to do: ecc@ecc is not installed",
    );
    expect(
      within(again).getByRole("button", { name: "Uninstall plugin" }),
    ).toBeDisabled();
  });

  it("test03_an_unknown_id_is_an_error_and_cannot_be_confirmed", async () => {
    render(<PluginsTab />);
    await askFor("ghost@x");
    const dialog = await screen.findByRole("dialog", { name: "Uninstall ghost@x" });
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "ghost@x is not an installed or known plugin",
    );
    expect(
      within(dialog).getByRole("button", { name: "Uninstall plugin" }),
    ).toBeDisabled();
    expect(ranArgv().some((argv) => argv.includes("--yes"))).toBe(false);
  });

  it("test04_cancel_leaves_the_plugin_installed", async () => {
    render(<PluginsTab />);
    await askFor("ecc@ecc");
    const dialog = await screen.findByRole("dialog", { name: "Uninstall ecc@ecc" });
    await within(dialog).findByRole("list", { name: "Plan" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(ranArgv().some((argv) => argv.includes("--yes"))).toBe(false);
  });
});
