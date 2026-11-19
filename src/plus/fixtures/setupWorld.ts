import type { CtlReply } from "./ctlWorld";

const PARTS = [
  {
    id: "repos",
    label: "Repositories",
    count: 3,
    notes: ["1 without a remote cannot be cloned again"],
  },
  { id: "servers", label: "Servers", count: 2, notes: [] },
  { id: "settings", label: "Settings", count: 1, notes: [] },
  { id: "history", label: "Sessions", count: 4, notes: [], sealed: true },
  { id: "secrets", label: "Secrets", count: 2, notes: [], sealed: true },
];

const NOT_INCLUDED = [
  "your code and anything uncommitted, stashed or unpushed",
  "server sign-in sessions (you sign in again)",
  "Claude Code login, SSH keys and git credentials",
  "files in .gitignore such as .env",
  "past conversations (sessions), unless you tick them",
  "secret values, unless you tick Secrets",
];

const REPOS = ["web", "docs", "scratch"].map((name) => ({
  branch: "main",
  dirty: 0,
  error: null,
  name,
  neverPushed: [],
  noRemote: name === "scratch",
  path: `~/code/${name}`,
  remote: name === "scratch" ? null : `git@example.invalid:me/${name}.git`,
  stashes: 0,
  unpushed: 0,
  untracked: 0,
  upstream: name === "scratch" ? null : "origin/main",
  worktrees: 0,
}));

/** A part as `setup parts` lists it and `setup export` repeats it. */
const partRow = (part: (typeof PARTS)[number]) => ({
  id: part.id,
  label: part.label,
  count: part.count,
  error: null,
  fileSize: 0,
  flagged: [] as string[],
  info: {},
  notes: part.notes,
  sealed: part.sealed === true,
});

/** The setup commands against a fixed file and one reset checklist. */
export function createSetupWorld() {
  const carry = ["browser", "keys", "licenses", "outside"].map((id) => ({
    id,
    label: id,
    ticked: false,
  }));
  const acked = new Set<string>();
  const finding = (id: string, kind: string, note: string) => ({
    id,
    kind,
    repo: id.split(":")[1],
    note,
    acked: acked.has(id),
  });
  let restored = false;
  const rows = () => [
    {
      id: "repo:~/code/web",
      label: "web",
      part: "repos",
      state: restored ? "here" : "add",
      note: "",
    },
    {
      id: "server:github",
      label: "github",
      part: "servers",
      state: "needs",
      note: "needs a secret",
    },
  ];

  return {
    run(key: string[], stdin?: string): CtlReply {
      const [, verb] = key;
      const flag = (name: string) => key[key.indexOf(name) + 1];
      if (verb === "parts") {
        return {
          ok: true,
          data: {
            encryption: true,
            minPassphrase: 12,
            lastExport: null,
            parts: PARTS.map((p) => ({ ...partRow(p), default: !p.sealed })),
            repos: REPOS,
            roots: ["~/code"],
            totalSize: 0,
          },
        };
      }
      if (verb === "export") {
        const dryRun = key.includes("--dry-run");
        const chosen = (flag("--parts") ?? "").split(",").filter(Boolean);
        const sealed = chosen.some((id) => PARTS.some((p) => p.id === id && p.sealed));
        if ((key.includes("--secrets") || sealed) && !dryRun && !stdin) {
          return {
            ok: false,
            error: { code: "usage", message: "the passphrase comes on stdin" },
          };
        }
        const parts = PARTS.filter((p) =>
          chosen.length ? chosen.includes(p.id) : !p.sealed,
        );
        return {
          ok: true,
          data: {
            dryRun,
            file: `${flag("--out")}/toolport-setup.zip`,
            name: "toolport-setup.zip",
            notIncluded: NOT_INCLUDED,
            parts: parts.map(partRow),
            tree: [
              { fileSize: 0, name: "manifest.json", part: null },
              ...parts.map((p) => ({
                count: p.count,
                fileSize: 0,
                kind: "file",
                name: `${p.id}.json`,
                part: p.id,
                sealed: p.sealed === true,
              })),
            ],
            ...(dryRun
              ? {
                  plan: { steps: [], summary: `${parts.length} parts, about 3674 bytes` },
                  totalSize: 3674,
                }
              : {
                  fileSize: 3674,
                  madeAt: new Date().toISOString(),
                  result: { undo: "delete the file" },
                  verified: true,
                }),
          },
        };
      }
      if (verb === "restore") {
        const apply = key.includes("--apply");
        if (apply && flag("--plan") !== "fixture-plan") {
          return {
            ok: false,
            error: { code: "stale_plan", message: "the file changed since the plan" },
          };
        }
        if (apply) restored = true;
        return {
          ok: true,
          data: {
            applied: apply,
            dryRun: !apply,
            file: flag("--file") ?? key[2],
            file_info: PARTS.filter((p) => !p.sealed).map((p) => ({
              count: p.count,
              fileSize: 0,
              id: p.id,
              label: p.label,
              sealed: false,
              standing: "ok",
            })),
            locked: false,
            plan: "fixture-plan",
            rows: rows(),
            summary: {
              add: restored ? 0 : 1,
              here: restored ? 1 : 0,
              conflict: 0,
              needs: 1,
              skip: 0,
            },
          },
        };
      }
      if (verb === "undo") {
        if (!restored)
          return {
            ok: false,
            error: { code: "not_found", message: "no restore run to undo" },
          };
        restored = false;
        return { ok: true, data: { undone: true } };
      }
      if (verb === "check") {
        for (const [flagName, on] of [
          ["--tick", true],
          ["--untick", false],
        ] as const) {
          const id = flag(flagName);
          const item = carry.find((c) => c.id === id);
          if (key.includes(flagName) && item) item.ticked = on;
        }
        if (key.includes("--ack")) acked.add(flag("--ack"));
        const blockers = [
          finding("unpushed:~/code/web", "unpushed", "1 commits are on no remote"),
        ];
        const open = blockers.filter((b) => !b.acked).length;
        return {
          ok: true,
          data: {
            blockers,
            amber: [],
            carry,
            lastExport: null,
            open: { blockers: open, carry: carry.filter((c) => !c.ticked).length },
            ready: open === 0 && carry.every((c) => c.ticked),
            repos: REPOS.length,
          },
        };
      }
      return {
        ok: false,
        error: { code: "usage", message: `unknown setup verb ${verb}` },
      };
    },
  };
}
