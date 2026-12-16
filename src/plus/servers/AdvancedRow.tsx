import { useEffect, useId, useState, type ReactNode } from "react";
import { SlidersHorizontal } from "lucide-react";
import { toast } from "sonner";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Switch } from "@/components/ui/switch";
import { toastError } from "@/lib/toast";
import { cn } from "@/lib/utils";
import type { ProbeResult, ServerEntry } from "@/lib/types";
import { errorText } from "../settings/useCtl";
import {
  bridgeWith,
  changedCount,
  editable,
  minutesText,
  parseLimit,
  span,
  summaryLine,
  toolsLine,
  valuesOf,
  type Values,
} from "./advancedModel";
import {
  setCallLimit,
  setInteropSwitch,
  setSerial,
  setToolListing,
  setVia,
  type InteropSwitch,
} from "./commands";
import type { ServerInfoData } from "./data";
import { Help, Setting } from "./AdvancedParts";
import { OperationRow } from "./OperationRow";
import { restart, useRestartState } from "./restartStore";
import { ToolBudgets } from "./ToolBudgets";
import type { Loaded } from "./useLoad";

const QUESTIONS = "Let the server ask me questions";
const INSTRUCTIONS = "Pass the server's instructions to the model";

const SERIAL_LABEL = "Run calls one at a time";

const SWITCH_LABEL: Record<InteropSwitch, string> = {
  declareClientCapabilities: QUESTIONS,
  forwardInstructions: INSTRUCTIONS,
};

function ToolListing({
  value,
  tools,
  busy,
  onChange,
}: {
  value: Values["mode"];
  tools: number | null;
  busy: boolean;
  onChange: (mode: Values["mode"]) => void;
}) {
  const id = useId();
  const options: Array<[Values["mode"], string]> = [
    ["auto", "Auto"],
    ["search", "Search only"],
  ];
  return (
    <Setting
      title="Tool listing"
      registryKey="mode"
      titleId={id}
      control={
        <div
          role="radiogroup"
          aria-labelledby={id}
          className="inline-flex rounded-md border border-border p-0.5"
        >
          {options.map(([mode, label]) => (
            <button
              key={mode}
              type="button"
              role="radio"
              aria-checked={value === mode}
              disabled={busy}
              onClick={() => value !== mode && onChange(mode)}
              className={cn(
                "h-7 rounded-sm px-2.5 text-sm font-medium focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none disabled:opacity-60",
                value === mode
                  ? "bg-primary text-primary-foreground"
                  : "text-muted-foreground hover:bg-muted",
              )}
            >
              {label}
            </button>
          ))}
        </div>
      }
    >
      <p className="text-meta text-muted-foreground" aria-live="polite">
        {toolsLine(value, tools)}
      </p>
      <Help
        fallback="Auto"
        change="One server has hundreds of tools that crowd the model's context before you ask anything. Search only keeps them out of the way until they are needed."
        takes="With the next tool list a client asks for. No restart. A client that is already running may need to reconnect to see the change."
      />
    </Setting>
  );
}

function Connection({
  value,
  busy,
  onChange,
}: {
  value: Values["via"];
  busy: boolean;
  onChange: (via: Values["via"]) => void;
}) {
  const id = useId();
  const options: Array<[Values["via"], string]> = [
    ["gateway", "Gateway"],
    ["direct", "Direct entry only"],
  ];
  return (
    <Setting
      title="Connection"
      registryKey="via"
      titleId={id}
      control={
        <div
          role="radiogroup"
          aria-labelledby={id}
          className="inline-flex rounded-md border border-border p-0.5"
        >
          {options.map(([via, label]) => (
            <button
              key={via}
              type="button"
              role="radio"
              aria-checked={value === via}
              disabled={busy}
              onClick={() => value !== via && onChange(via)}
              className={cn(
                "h-7 rounded-sm px-2.5 text-sm font-medium focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none disabled:opacity-60",
                value === via
                  ? "bg-primary text-primary-foreground"
                  : "text-muted-foreground hover:bg-muted",
              )}
            >
              {label}
            </button>
          ))}
        </div>
      }
    >
      <p className="text-meta text-muted-foreground" aria-live="polite">
        {value === "direct"
          ? "No gateway connects to it, so it stays off here. A client gets it as its own entry (client direct add) and signs in to it by itself."
          : "Clients reach it through the gateway, like any other server."}
      </p>
      <Help
        fallback="Gateway"
        change="The server refuses Toolport's sign-in, for example Figma, which only admits the clients it approved. Direct entry only keeps the gateway from trying, and the client connects to it itself."
        takes="At once: the server is switched off, or on again when you go back to Gateway. Access sets, approvals and search do not cover a direct entry."
      />
    </Setting>
  );
}

function SwitchSetting({
  name,
  on,
  busy,
  onChange,
  help,
  children,
}: {
  name: InteropSwitch;
  on: boolean;
  busy: boolean;
  onChange: (on: boolean) => void;
  help: ReactNode;
  children?: ReactNode;
}) {
  const id = useId();
  return (
    <Setting
      title={SWITCH_LABEL[name]}
      registryKey={name}
      titleId={id}
      control={
        <Switch
          aria-labelledby={id}
          checked={on}
          disabled={busy}
          onCheckedChange={onChange}
        />
      }
    >
      {help}
      {children}
    </Setting>
  );
}

function SerialSwitch({
  on,
  busy,
  onChange,
}: {
  on: boolean;
  busy: boolean;
  onChange: (on: boolean) => void;
}) {
  const id = useId();
  return (
    <Setting
      title={SERIAL_LABEL}
      registryKey="serial"
      titleId={id}
      control={
        <Switch
          aria-labelledby={id}
          checked={on}
          disabled={busy}
          onCheckedChange={onChange}
        />
      }
    >
      <p className="text-meta text-muted-foreground">
        Run one call at a time; use only when the server cannot interleave requests.
        Further calls wait their turn in the order they came, and the wait does not count
        against a call&apos;s time. Other servers are not slowed down.
      </p>
      <Help
        fallback="Off"
        change="The server mixes up answers, or fails, when two calls are in flight at once, for example because it has a single browser session or one database connection."
        takes="With the next call. No restart. Reading resources and prompts is not queued."
      />
    </Setting>
  );
}

function CallLimit({
  server,
  info,
  onSaved,
}: {
  server: ServerEntry;
  info: ServerInfoData;
  onSaved: () => void;
}) {
  const id = useId();
  const stored = info.maxRequestTimeoutMs;
  const [draft, setDraft] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);
  const [saving, setSaving] = useState(false);
  const { interop } = info;
  const window = info.requestTimeoutMs ?? interop.defaultRequestTimeoutMs;

  const text = draft ?? (stored === null ? "" : minutesText(stored));
  const parsed = parseLimit(text);
  const next = parsed.kind === "ok" ? parsed.ms : null;
  const valid = parsed.kind !== "error";
  const differs = valid && next !== stored;
  const label = `${server.name}`;

  async function save(limit: number | null) {
    setSaving(true);
    try {
      await setCallLimit(info.id, limit);
      setDraft(null);
      setSaved(true);
      onSaved();
    } catch (error) {
      toastError(`Could not save the call limit of ${label}`, {
        description: errorText(error),
      });
    } finally {
      setSaving(false);
    }
  }

  const now = bridgeWith(info, stored, server.name);
  const after = bridgeWith(info, next, server.name);
  const origin = (bridge: typeof now) =>
    bridge.setBy === null
      ? "the bridge's own minimum"
      : bridge.setBy === server.name
        ? `${server.name} (this server)`
        : bridge.setBy;

  let message: ReactNode = null;
  let tone: "error" | "note" | "ok" = "note";
  if (parsed.kind === "error") {
    message = parsed.message;
    tone = "error";
  } else if (parsed.kind === "ok" && parsed.ms < window) {
    message = `Calls are not cut before the request timeout of ${span(window)}, so ${span(parsed.ms)} has no effect. Raise it, or lower the request timeout in Edit.`;
  } else if (saved && !differs) {
    message = "Saved. Applies to the next call.";
    tone = "ok";
  } else if (parsed.kind === "default") {
    message = `Empty means the default, ${span(interop.defaultLimitMs)}.`;
  }

  return (
    <Setting
      title="Longest a call may run"
      registryKey="maxRequestTimeoutMs"
      titleId={id}
    >
      <p className="text-meta text-muted-foreground">
        Normally a call to a local server is cut after its request timeout ({span(window)}{" "}
        without a sign of life, set in Edit). If the server keeps reporting progress,
        Toolport keeps waiting, but never longer than this.
      </p>
      {editable(stored) ? (
        <>
          <div className="flex flex-wrap items-center gap-2">
            <label htmlFor={`${id}-limit`} className="text-meta text-muted-foreground">
              Limit
            </label>
            <Input
              id={`${id}-limit`}
              inputMode="decimal"
              className="w-24"
              value={text}
              aria-invalid={parsed.kind === "error"}
              aria-describedby={`${id}-message`}
              onChange={(event) => {
                setDraft(event.target.value);
                setSaved(false);
              }}
            />
            <span className="text-meta text-muted-foreground">
              minutes
              {parsed.kind === "ok" && ` = ${span(parsed.ms)}`}
            </span>
            <Button
              size="sm"
              disabled={!differs || saving}
              onClick={() => void save(next)}
            >
              Save
            </Button>
            <Button
              variant="ghost"
              size="sm"
              disabled={stored === null || saving}
              onClick={() => void save(null)}
            >
              Use default ({minutesText(interop.defaultLimitMs)})
            </Button>
          </div>
          <p
            id={`${id}-message`}
            role={tone === "error" ? "alert" : undefined}
            className={cn(
              "text-meta",
              tone === "error"
                ? "text-destructive"
                : tone === "ok"
                  ? "text-success"
                  : "text-muted-foreground",
            )}
          >
            {message}
          </p>
        </>
      ) : (
        <p className="text-meta">
          <span className="font-medium">{span(stored ?? 0)}</span>
          <span className="text-muted-foreground">
            {" "}
            · set from the command line, below the 1 minute this field takes. Change it
            with{" "}
          </span>
          <code className="font-mono text-xs break-all">
            toolportctl server edit {info.name} --max-request-timeout-ms
            &lt;ms&gt;|default
          </code>
        </p>
      )}
      <p className="text-meta text-muted-foreground" data-testid="bridge-line">
        The bridge follows. Clients that connect through Toolport&apos;s command-line
        bridge (<code className="font-mono text-xs">toolport-stdio</code>) used to give up
        after {span(interop.bridgeBaseMs)}. They now wait for the longest limit among your
        enabled local servers, plus {span(interop.bridgeGraceMs)}.{" "}
        {differs && info.enabled ? (
          after.ceilingMs === now.ceilingMs && after.setBy === now.setBy ? (
            <>
              Stays <strong>{span(after.ceilingMs)}</strong>, set by {origin(after)}.
            </>
          ) : (
            <>
              After saving: <strong>{span(after.ceilingMs)}</strong>, set by{" "}
              {origin(after)}. It was {span(now.ceilingMs)}.
            </>
          )
        ) : (
          <>
            Right now: <strong>{span(now.ceilingMs)}</strong>
            {now.setBy === server.name && stored === null
              ? `, from the default limit of ${span(interop.defaultLimitMs)}.`
              : `, set by ${origin(now)}.`}
          </>
        )}
      </p>
      <details className="text-meta">
        <summary className="w-fit cursor-pointer rounded-md text-muted-foreground select-none hover:text-foreground focus-visible:ring-1 focus-visible:ring-ring focus-visible:outline-none">
          How long calls work
        </summary>
        <ul className="mt-1.5 flex flex-col gap-1">
          <li>
            <span className="font-medium">No progress reported:</span> cut after{" "}
            {span(window)}.
          </li>
          <li>
            <span className="font-medium">Progress every few seconds:</span> each report
            starts a new {span(window)} wait.
          </li>
          <li>
            <span className="font-medium">Progress, reaches the limit:</span> stopped at
            the limit you set.
          </li>
        </ul>
        <p className="mt-1.5 text-muted-foreground">
          Waiting for you to answer a question the server asked does not count against
          either limit. A call that reports no progress, or whose client sent no progress
          token, keeps the plain request timeout.
        </p>
        <p className="mt-1.5 text-muted-foreground">
          What the client shows when the limit stops a call:
        </p>
        <code className="mt-1 block rounded-md bg-muted px-2 py-1.5 font-mono text-xs break-words">
          timed out waiting for &apos;tools/call&apos; response: the call reached its
          absolute cap (maxRequestTimeoutMs) while the server was still reporting progress
        </code>
      </details>
    </Setting>
  );
}

export interface AdvancedRowProps {
  server: ServerEntry;
  enabled: boolean;
  health?: ProbeResult;
  info: Loaded<ServerInfoData>;
}

/** The fork's per-server settings that no connection dialog carries: how the tools are listed,
 * the two interop switches and the longest a call may run. The mode and the switches apply at
 * once with Undo; the call limit has Save. A change that needs a restart says so and offers the
 * Runtime row's restart. */
export function AdvancedRow({ server, enabled, health, info }: AdvancedRowProps) {
  const [open, setOpen] = useState<boolean | null>(null);
  const [override, setOverride] = useState<{
    base: ServerInfoData | null;
    patch: Partial<Values>;
  }>({ base: null, patch: {} });
  const [busy, setBusy] = useState<string | null>(null);
  const [told, setTold] = useState<{ baseline: boolean; at: number } | null>(null);
  const runtime = useRestartState(server.id);
  const data = info.data;
  const reloadInfo = info.reload;
  const restartedAt = runtime.last?.status === "restarted" ? runtime.last.at : null;

  useEffect(() => {
    if (restartedAt !== null) reloadInfo();
  }, [restartedAt, reloadInfo]);

  if (!data) {
    return (
      <OperationRow
        icon={<SlidersHorizontal />}
        title="Advanced"
        sub={
          info.error
            ? `Could not read its settings: ${info.error}`
            : "Reading its settings…"
        }
        tone={info.error ? "danger" : undefined}
      />
    );
  }

  const values = {
    ...valuesOf(data),
    ...(override.base === data ? override.patch : {}),
  };
  const serverId = data.id;
  const local = data.transport === "stdio";
  const isOpen = open ?? false;
  const changed = changedCount(values);
  const tools = health?.ok ? health.toolCount : null;
  const running = enabled && health?.ok === true;

  const restartedSince = (at: number) =>
    runtime.last?.status === "restarted" && runtime.last.at > at;
  const toldHere =
    told !== null && !restartedSince(told.at)
      ? values.declareClientCapabilities !== told.baseline
      : false;
  const notToldYet = values.declareClientCapabilities && data.interop.pendingRedeclare;
  const stillTold = toldHere || notToldYet;

  async function applyChange(
    key: string,
    patch: Partial<Values>,
    run: () => Promise<unknown>,
    undo: () => void,
    message: string,
  ) {
    setBusy(key);
    setOverride((current) => ({
      base: data,
      patch: { ...(current.base === data ? current.patch : {}), ...patch },
    }));
    try {
      await run();
      info.reload();
      toast.success(message, { action: { label: "Undo", onClick: undo } });
    } catch (error) {
      setOverride({ base: null, patch: {} });
      toastError(`Could not change ${key}`, { description: errorText(error) });
    } finally {
      setBusy(null);
    }
  }

  function chooseMode(mode: Values["mode"]) {
    const before = values.mode;
    const label = mode === "search" ? "Search only" : "Auto";
    const leaves =
      mode === "search" && tools !== null
        ? ` ${tools} ${tools === 1 ? "tool leaves" : "tools leave"} the list.`
        : "";
    void applyChange(
      "the tool listing",
      { mode },
      () => setToolListing(serverId, mode),
      () => chooseMode(before),
      `Tool listing for ${server.name}: ${label}.${leaves}`,
    );
  }

  function chooseVia(via: Values["via"]) {
    const before = values.via;
    void applyChange(
      "the connection",
      { via },
      () => setVia(serverId, via),
      () => chooseVia(before),
      via === "direct"
        ? `${server.name}: direct entry only. The gateway leaves it switched off.`
        : `${server.name}: through the gateway again, and switched on.`,
    );
  }

  function chooseSwitch(name: InteropSwitch, on: boolean) {
    if (name === "declareClientCapabilities" && running) {
      const current = told && !restartedSince(told.at) ? told : null;
      setTold(current ?? { baseline: !on, at: Date.now() });
    }
    void applyChange(
      SWITCH_LABEL[name],
      { [name]: on },
      () => setInteropSwitch(serverId, name, on),
      () => chooseSwitch(name, !on),
      `${SWITCH_LABEL[name]}: ${on ? "on" : "off"} for ${server.name}.`,
    );
  }

  function chooseSerial(on: boolean) {
    void applyChange(
      SERIAL_LABEL,
      { serial: on },
      () => setSerial(serverId, on),
      () => chooseSerial(!on),
      `${SERIAL_LABEL}: ${on ? "on" : "off"} for ${server.name}.`,
    );
  }

  let note: string | null = null;
  if (!enabled) {
    note = `${server.name} is off. Your settings are saved and are read the next time it starts.`;
  } else if (!running) {
    note = `${server.name} is not connected yet. Your settings are saved and are read when it starts, so there is nothing to restart.`;
  }

  const callRunning = runtime.phase.kind === "busy" || runtime.phase.kind === "waiting";
  const pending = stillTold && running && (
    <div
      role="status"
      className="flex flex-col gap-2 rounded-md border border-border bg-muted/50 p-2.5 text-meta"
    >
      <p>
        {values.declareClientCapabilities ? (
          <>
            <span className="font-medium">Not told yet.</span> {server.name} is running
            and was started without this. It is told the next time a client connects
            (Toolport restarts it once then, and not while a call is running), or you can
            restart it now.
          </>
        ) : (
          <>
            <span className="font-medium">Still told.</span> {server.name} is running and
            was started with this. It stops being told at its next start, or you can
            restart it now.
          </>
        )}
      </p>
      {callRunning ? (
        <p className="text-muted-foreground">
          A call is running. The Runtime row asks whether to wait or restart anyway.
        </p>
      ) : (
        <div>
          <Button
            variant="outline"
            size="sm"
            disabled={runtime.phase.kind === "asking"}
            onClick={() => void restart(server.id, server.name)}
          >
            Restart now
          </Button>
        </div>
      )}
    </div>
  );

  return (
    <OperationRow
      icon={<SlidersHorizontal />}
      title="Advanced"
      sub={summaryLine(values, data.interop, local)}
      badge={
        changed === 0 ? (
          <Badge variant="off">Defaults</Badge>
        ) : (
          <Badge variant="info">{changed} changed</Badge>
        )
      }
      open={isOpen}
      onToggle={() => setOpen(!isOpen)}
    >
      {note && <p className="text-meta text-muted-foreground">{note}</p>}
      <ToolListing
        value={values.mode}
        tools={tools}
        busy={busy !== null}
        onChange={chooseMode}
      />
      <Connection value={values.via} busy={busy !== null} onChange={chooseVia} />
      <SwitchSetting
        name="declareClientCapabilities"
        on={values.declareClientCapabilities}
        busy={busy !== null}
        onChange={(on) => chooseSwitch("declareClientCapabilities", on)}
        help={
          <>
            <p className="text-meta text-muted-foreground">
              Some servers ask you to confirm a risky step, for example before deleting a
              database. They only ask when the client says it can show questions, and
              Toolport sits in between, so by default it tells the server nothing is
              possible. On: Toolport tells the server what your clients can do: ask you
              questions, list project folders and let the server ask the model.
            </p>
            <Help
              fallback="Off"
              change={`A server never asks for confirmation although its documentation says it does, or it refuses a risky action because "the client does not support questions". Leave it off for servers that never ask.`}
              takes="The server has to be told when it starts. A running server is restarted once when a client that can do more connects, or restart it now from the Runtime row. Needs no restart if the server is not running yet."
            />
          </>
        }
      >
        {pending}
      </SwitchSetting>
      <SwitchSetting
        name="forwardInstructions"
        on={values.forwardInstructions}
        busy={busy !== null}
        onChange={(on) => chooseSwitch("forwardInstructions", on)}
        help={
          <>
            <p className="text-meta text-muted-foreground">
              Many servers carry a short how-to for the model (&quot;use tool A before
              tool B&quot;). By default the model only reads Toolport&apos;s own text. On:
              the server&apos;s text is added after it, under the heading{" "}
              <em>Instructions from server &quot;{server.name}&quot;</em>. At most 4,096
              characters, cleaned of control characters, and left out when it looks like
              it tries to override you.
            </p>
            <Help
              fallback="Off"
              change="A server with many tools is used badly without its own guidance. Leave it off for servers you do not fully trust: this text goes into the model's context."
              takes="When a client starts a new session. No restart. Sessions already running keep what they have."
            />
          </>
        }
      />
      <SerialSwitch on={values.serial} busy={busy !== null} onChange={chooseSerial} />
      {local ? (
        <>
          <CallLimit key={data.id} server={server} info={data} onSaved={info.reload} />
          <ToolBudgets
            key={data.id}
            serverName={server.name}
            info={data}
            onSaved={info.reload}
          />
        </>
      ) : (
        <Setting
          title="Longest a call may run"
          registryKey="maxRequestTimeoutMs"
          titleId={`${server.id}-limit-remote`}
          control={<Badge variant="off">Local servers only</Badge>}
        >
          <p className="text-meta text-muted-foreground">
            Not used for remote servers. A call to a remote server waits for its request
            timeout (set in Edit) and no longer, even if the server reports progress.
          </p>
        </Setting>
      )}
      {!local && (
        <Setting
          title="Time budget per tool"
          registryKey="toolBudgets"
          titleId={`${server.id}-budgets-remote`}
          control={<Badge variant="off">Local servers only</Badge>}
        >
          <p className="text-meta text-muted-foreground">
            A call to a remote server waits for its request timeout (set in Edit),
            whatever tool it calls.
          </p>
        </Setting>
      )}
    </OperationRow>
  );
}
