import { useState } from "react";
import { Puzzle, Trash2 } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { EmptyState } from "@/components/ui/empty-state";
import { uninstallPlugin } from "./commands";
import { AskDialog, FileLines, Mono, PlanSteps, WriteDialog } from "./dialogs";

function UninstallPluginDialog({ onClose }: { onClose: () => void }) {
  return (
    <AskDialog
      title="Uninstall a plugin"
      description="Runs Claude Code's own `claude plugin uninstall` for your user. The plan comes first; nothing is removed until you confirm."
      label="Plugin id"
      placeholder="name@marketplace"
      onClose={onClose}
      next={(id, back) => (
        <WriteDialog
          title={`Uninstall ${id}`}
          description="Claude Code removes the plugin. Toolport deletes nothing itself, and sessions that are already running keep the plugin until they restart."
          confirmLabel="Uninstall plugin"
          destructive
          preview={() => uninstallPlugin(id, false)}
          render={(data) => (
            <div className="flex flex-col gap-3">
              <PlanSteps plan={data.plan} />
              <FileLines title="Installed for" files={data.otherScopes} />
              {data.cachePath && !data.nothingToDo && <Mono>{data.cachePath}</Mono>}
              <Button variant="ghost" size="sm" className="self-start" onClick={back}>
                Change the plugin
              </Button>
            </div>
          )}
          blocked={(data) => (data.nothingToDo ? data.plan.summary : null)}
          confirm={() => uninstallPlugin(id, true)}
          onClose={onClose}
          onDone={onClose}
        />
      )}
    />
  );
}

/** The plugin list is not ported: the tab says so, and takes an id for the one write that works
 * today, uninstalling a plugin for the user. */
export default function PluginsTab() {
  const [asking, setAsking] = useState(false);
  return (
    <>
      <EmptyState
        icon={<Puzzle />}
        title={
          <span className="inline-flex items-center gap-2">
            Plugins <Badge variant="info">Planned</Badge>
          </span>
        }
        description="Installed Claude Code plugins, their marketplaces and updates arrive in a later slice. Turning a plugin off in one folder works today in Context."
        action={
          <Button variant="outline" size="sm" onClick={() => setAsking(true)}>
            <Trash2 /> Uninstall a plugin…
          </Button>
        }
      />
      {asking && <UninstallPluginDialog onClose={() => setAsking(false)} />}
    </>
  );
}
