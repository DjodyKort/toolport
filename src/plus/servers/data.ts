/** The `data` of the toolportctl envelopes the Servers screen reads. The Rust goldens under
 * plus/fixtures/ctl-envelopes and plus/fixtures/selfmcp-envelopes are the source; data.test.ts
 * parses every server golden against these shapes. */

import type { AuthRow, LoginState } from "../bridge/data";

export type ServerTransport = "stdio" | "http" | "sse";

export interface ServerListRow {
  id: string;
  name: string;
  enabled: boolean;
  transport: ServerTransport;
  via: "gateway" | "direct";
  /** `<group>/<name>` when the server is one of several accounts of a service. */
  account: string | null;
}

export interface ServerListData {
  /** An access set id; `null` means every enabled server. */
  defaultAccess: string | null;
  servers: ServerListRow[];
}

export interface ServerEnvKey {
  key: string;
  secret: boolean;
}

/** How the stdio bridge's wait follows the call limits of the enabled servers. The `Ms` constants are
 * the backend's own, so the screen's preview agrees with what the bridge does. */
export interface InteropData {
  /** How long the bridge keeps a call open now. */
  bridgeCeilingMs: number;
  /** The server whose limit sets it; `null` while the bridge keeps its base wait. */
  bridgeSetBy: string | null;
  /** The longest per-call wait among the other enabled servers. */
  otherLongest: { name: string; ceilingMs: number } | null;
  defaultLimitMs: number;
  defaultRequestTimeoutMs: number;
  bridgeBaseMs: number;
  bridgeGraceMs: number;
  /** A running gateway has the server connected with fewer client capabilities than its clients
   * declared since, and the server opted in to being told them. It learns them at the next client
   * connect or restart. */
  pendingRedeclare: boolean;
}

export interface ServerInfoData {
  id: string;
  name: string;
  enabled: boolean;
  transport: ServerTransport;
  command: string | null;
  args: string[];
  url: string | null;
  cwd: string | null;
  env: ServerEnvKey[];
  inheritEnv: boolean;
  /** `search` keeps the server's tools out of a Full tool list; they stay callable and searchable. */
  mode: "auto" | "search";
  /** `direct`: no gateway connects to the server; clients get it as a direct entry. Set with
   * `server via`. */
  via: "gateway" | "direct";
  /** `<group>/<name>` such as `figma/cf`; set with `server edit --account`. */
  account: string | null;
  declareClientCapabilities: boolean;
  forwardInstructions: boolean;
  /** Longest a call to a local server may run while it reports progress; `null` means the default. */
  maxRequestTimeoutMs: number | null;
  /** Seconds a call to a tool may run, by the tool's own name; set with `server edit --tool-budget`. */
  toolBudgets: Record<string, number>;
  /** The gateway sends this server one call at a time; set with `server edit --serial`. */
  serial: boolean;
  /** The server's own request timeout (set in Edit); `null` means the default. */
  requestTimeoutMs: number | null;
  interop: InteropData;
  disabledTools: string[];
  source: string | null;
  /** Ids of the access sets that list the server. */
  accessSets: string[];
}

export interface ModeData {
  id: string;
  name: string;
  mode: "auto" | "search";
  changed: boolean;
}

export interface ServerViaData {
  id: string;
  name: string;
  via: "gateway" | "direct";
  enabled: boolean;
  changed: boolean;
}

export interface EditData {
  id: string;
  changed: string[];
}

export type RestartStatus =
  "restarted" | "failed" | "not_running" | "requested" | "dry_run" | "busy";

/** One gateway process's answer. Servers that run once per project folder will add a `root` per
 * row; the screen shows it when it is there. */
export interface RestartGateway {
  pid: number;
  restarted: boolean;
  detail: string;
  inFlight?: number;
  root?: string;
}

export interface RestartData {
  id: string;
  name: string;
  status: RestartStatus;
  gateways: RestartGateway[];
}

export interface UninstallData {
  id: string;
  name: string;
  dryRun: boolean;
  clients: unknown[];
  secretsRemoved: string[];
}

export interface AccessSetRow {
  id: string;
  name: string;
  serverIds: string[];
}

export interface AccessSetsData {
  defaultAccess: string | null;
  accessSets: AccessSetRow[];
}

/** What `client reach` says about one scope: the default access, a client or a folder mapping. */
export interface ReachScope {
  accessSet: string | null;
  accessSetName: string | null;
  /** The scope names an access set that no longer exists, so it reaches nothing. */
  missing: boolean;
  /** Ids of the enabled servers it reaches. */
  servers: string[];
}

export interface ReachClient extends ReachScope {
  id: string;
  name: string;
  /** The client holds Toolport's gateway entry. */
  gateway: boolean;
  /** The client has an access set of its own; otherwise it follows the default access. */
  ownSet: boolean;
}

export interface ReachFolder extends ReachScope {
  path: string;
}

export interface ReachSet {
  id: string;
  name: string;
  listed: string[];
  reached: string[];
  default: boolean;
  /** Ids of the clients that use this set. */
  clients: string[];
  folders: string[];
}

export interface ReachServer {
  id: string;
  name: string;
  enabled: boolean;
  listedIn: string[];
  default: boolean;
  clients: string[];
  folders: string[];
  direct: Array<{ client: string; state: string }>;
  /** On, and reached by no access set. */
  unreached: boolean;
}

export interface ReachFinding {
  kind: "unreached" | "folder-outranks" | "missing-set" | "direct-orphan";
  server: string | null;
  client: string | null;
  folder: string | null;
  servers: string[];
  text: string;
}

export interface ReachData {
  defaultAccess: ReachScope | null;
  accessSets: ReachSet[];
  clients: ReachClient[];
  folders: ReachFolder[];
  servers: ReachServer[];
  findings: ReachFinding[];
  /** The rows the Access check of Attention shows: what is worth a look about who reaches what. */
  accessRows: Array<{
    id: string;
    title: string;
    detail: string;
    action: { label: string; command: string[] };
  }>;
}

export interface MembershipData {
  name: string;
  enabled: boolean;
  accessSets: string[];
}

export interface SecretGetData {
  server: string;
  key: string;
  set: true;
  /** Only in the answer of `--reveal`. */
  value?: string;
}

export interface SecretSetData {
  server: string;
  key: string;
  stored: true;
}

export interface SecretRemoveData {
  server: string;
  key: string;
  removed: true;
}

export interface ProbeReport {
  server: string;
  ran: boolean;
  skipped: string | null;
  tracked: { reason: string; since: number; state: string };
  /** Unix seconds. */
  nextDueAt: number;
}

export interface ProbeData {
  counts: Record<LoginState, number>;
  mode: "due" | "all" | "server";
  probes: ProbeReport[];
  failures: Array<{ server: string; error: string }>;
  servers: AuthRow[];
}

export interface LoginData {
  server: string;
  name: string;
  flow: "stdio" | "browser";
  consentUrl: string | null;
  signedIn: boolean;
  message: string;
  probe: ProbeReport | null;
  servers: AuthRow[];
}

export type RepoState =
  "up_to_date" | "behind" | "dirty" | "diverged" | "detached" | "no_upstream" | "busy";

/** One server that runs from a git checkout, as `server repo status` reports it. */
export interface RepoRowData {
  server: string;
  id: string;
  root: string;
  branch: string | null;
  head: string | null;
  remote: string | null;
  url: string | null;
  upstream: string | null;
  upstreamHead: string | null;
  ahead: number;
  behind: number;
  dirty: number;
  unpushed: number;
  state: RepoState;
  checkedAt: string | null;
  error: string | null;
}

export interface RepoStatusData {
  repos: RepoRowData[];
}

export interface RepoCheckData {
  checkedAt: string;
  repos: Array<{ server: string; ok: boolean; error?: string }>;
}

export interface RepoPlan {
  server: string;
  id: string;
  root: string;
  branch: string | null;
  upstream: string | null;
  from: string | null;
  to: string | null;
  commits: Array<{ id: string; subject: string }>;
  commitsTotal: number;
  files: Array<{ status: string; path: string }>;
  filesTotal: number;
  sharedWith: string[];
  refusal: { code: string; message: string } | null;
  build: {
    command: string | null;
    remembered: boolean;
    blocked?: string | null;
    timeoutSeconds: number;
  };
  /** `null` when no gateway answered: nothing is running that a restart could cut. */
  inFlight: number | null;
  planHash: string;
  undo: string;
}

export interface RepoSwitchPlan {
  server: string;
  id: string;
  root: string;
  fromBranch: string | null;
  fromHead: string | null;
  toBranch: string;
  toHead: string;
  machine: string;
  createsBranch: boolean;
  build: { command: string | null; remembered: boolean };
  refusal: { code: string; message: string } | null;
  planHash: string;
}

export interface RepoPlanData {
  plan: RepoPlan;
}

export interface RepoBuildRun {
  command: string;
  ok: boolean;
  exitCode: number;
  elapsedMs: number;
  output: string;
}

export interface RepoDoneData {
  applied: boolean;
  server: string;
  id: string;
  root: string;
  branch: string;
  from: string;
  to: string;
  build: RepoBuildRun | null;
  restart: { status: string; detail: string } | null;
  warnings: string[];
  undo: string;
  /** Set by a branch switch: the branch it left. */
  fromBranch?: string;
}

export type PackageKind = "npm" | "pypi" | "docker" | "github";

export interface PackageChange {
  field: string;
  from: string;
  to: string;
}

/** What `server update --dry-run` reports: the exact registry change, nothing written. */
export interface PackageUpdatePlan {
  server: string;
  id: string;
  kind: PackageKind;
  package: string;
  from: string;
  to: string;
  downgrade: boolean;
  /** The pin is an image digest that follows a tag, not a version number. */
  digest: boolean;
  /** The registry (or GitHub) was asked in this plan whether the version exists. */
  verified: boolean;
  changes: PackageChange[];
  /** Set for a GitHub release: the file that replaces the installed binary. */
  release: {
    tag: string;
    asset: { name: string; size: number };
    /** `null` when the publisher gives no checksum, so the file cannot be verified. */
    checksum: { source: string } | null;
    file: string;
    verifyCommand: boolean;
  } | null;
  refusal: { code: string; message: string } | null;
  /** `null` when no gateway answered: nothing is running that a restart could cut. */
  inFlight: number | null;
  planHash: string;
  /** The command that applies this plan; `null` when the plan is refused. */
  apply: string | null;
  undo: string;
}

export interface PackageUpdatePlanData {
  plan: PackageUpdatePlan;
}

export interface PackageUpdateDone {
  applied: boolean;
  server: string;
  id: string;
  kind: PackageKind;
  package: string;
  from: string;
  to: string;
  changes: PackageChange[];
  restart: { status: string; detail: string } | null;
  warnings: string[];
  undo: string;
}

/** What `server update a b --dry-run` (or `--all`) reports: every server's plan under one hash. */
export interface PackageBatchPlan {
  count: number;
  plans: PackageUpdatePlan[];
  planHash: string;
  apply: string;
  undo: string;
}

export interface PackageBatchPlanData {
  batch: PackageBatchPlan;
}

/** How one server of a batch ended: the result, or the error that stopped only that server. */
export interface PackageBatchResult {
  server: string;
  id: string;
  ok: boolean;
  result: PackageUpdateDone | null;
  error: { code: string; message: string } | null;
}

export interface PackageBatchDone {
  applied: number;
  failed: number;
  results: PackageBatchResult[];
  undo: string;
}

export type SourceState =
  | "up_to_date"
  | "update_available"
  | "unchecked"
  | "error"
  | "automatic"
  | "blocked"
  | "unknown";

/** One row of `server source`: where a server's code comes from and what is known of a newer one. */
export interface SourceRowData {
  server: string;
  id: string;
  kind: PackageKind | "git" | "none";
  state: SourceState;
  package: string | null;
  /** The tag a digest pin follows. */
  tracks: string | null;
  pinned: string | null;
  latest: string | null;
  checkedAt: string | null;
  error: string | null;
  manual: string | null;
  branch: string | null;
  upstream: string | null;
  behind: number;
  root: string | null;
}

export interface SourceData {
  sources: SourceRowData[];
}
