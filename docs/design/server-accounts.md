# Design: accounts per server

Status: approved 2026-12-16. All five phases are built.

## Problem

Some servers are used with more than one account: Figma (Codeforward and personal) and
google-docs (`cf` and personal). Toolport knows them as unrelated servers
(`google-docs-cf`, `google-docs-mcp`), and Figma cannot go through the gateway at all:
`https://api.figma.com/v1/oauth/mcp/register` answers 403 to every registration from
Toolport, whatever the request says (tested with `none`, `client_secret_post`,
`client_secret_basic`, minimal metadata, a localhost redirect). Figma only admits the
clients it approved. Toolport does not pretend to be one of them.

The risk to guard against is the wrong account in the wrong folder: a client folder must
not reach the personal Figma or Drive, and a personal folder not the Codeforward one.

## What the checks found

1. **Claude Code keeps a sign-in per entry name.** Its store keys MCP OAuth as
   `<name>|<hash of the URL>` (`figma-cf|d39d…`, `figma-personal|d39d…`), so two entries
   with the same URL sign in separately. The docs' "per endpoint" is the hash part.
2. **A folder can turn off a user-wide entry.** `deniedMcpServers` (`serverName`) is
   honoured in every settings file, `.claude/settings.local.json` included, and denies
   merge across files: a deny cannot be undone by another file.
3. **Most pieces exist already.**
   - `client direct add <server> --client claude-code` writes a remote entry with only
     its URL and records it under `plus.directEntries`; `ls`/`check` report drift.
   - Bundles have `mcp.deny`, written to `deniedMcpServers` in the folder's
     `settings.local.json`.
   - `context launch-profile policy --deny-direct` denies the direct entries an access set
     leaves out.

## What is missing

- **A server used only through direct entries.** A remote server Toolport cannot sign
  in to (Figma) still gets a gateway connection that fails on every start and shows as an
  error. The registry has `enabled`, but no CLI or self-MCP verb sets it, and "off" reads
  as "not used" rather than "used outside the gateway".
- **The link between accounts of one server.** Nothing says `figma-cf` and
  `figma-personal` are one server, so a bundle must name each entry by hand and nothing
  warns when a folder can reach both or neither.

## Proposal

Small, on top of what exists; no new storage for tokens.

1. **`via: direct` on a server.** No gateway connects to it: `server via <server> direct`
   (self-MCP `servers_set_via`, the Connection setting in the Advanced row) stores the key
   and switches the server off in one registry write; `gateway` removes the key and
   switches it on. `server ls` shows it as `direct`, or `direct+on` when someone switched it
   on again. The name is `via` because "reach" already means which access sets and clients
   reach a server (`client reach`).
2. **`account` on a server.** `<group>/<name>`, e.g. `figma/cf`, set with
   `server edit --account figma/cf` (`none` removes it) or `servers_update_config` with
   `account`. One account belongs to one server: a second claim is refused. `server ls` and
   `server info` show it. Server names stay free; `<group>-<name>` is the convention.
3. **Bundles name accounts, not entries.** `accounts: {figma: cf}` in a bundle denies the
   Claude Code direct entries of every other account of the group in that folder
   (`deniedMcpServers`, the key `mcp.deny` already writes; the entry names come from
   `plus.directEntries.claude-code`, else the server name). A gateway account cannot be
   denied per folder: apply says so and points at the folder's access set. Unknown groups
   and accounts are reported, not guessed. `odoo-work` gets `figma: cf`.
4. **The default outside bundles.** Denies cannot be undone per folder, so the personal
   account is the user-wide default and work folders deny it through their bundle; the
   Codeforward account is reachable everywhere. If that is too loose: the Codeforward
   entries are written to the bound folders only (project scope) instead of user-wide.
5. **google-docs moves to the same model** later: `google-docs-cf` and `google-docs-mcp`
   become `google-docs-cf` and `google-docs-personal` with `account` set, still through the
   gateway. No change to their tokens (`~/.config/google-docs-mcp/<profile>/token.json`).

Side fix, separate commit: the OAuth registration asks `token_endpoint_auth_method: none`
even when the server lists only `client_secret_*`. It should pick from what the server
supports and keep the returned secret in the vault. This does not unblock Figma.

## Phases

1. `via: direct` (registry field, switched off so no gateway connects, CLI, self-MCP and the
   Advanced row, tests). Done.
2. `account` on servers and `accounts:` in bundles, with lint (invalid names) and apply notes
   (unknown group or account, a gateway account). Done.
3. Figma set up with it: `figma-cf` and `figma-personal` direct to Claude Code, `odoo-work`
   on `figma: cf`; sign in to each with `claude mcp login <name>` in a terminal. Done; the
   sign-ins are the user's.
4. google-docs onto the model: `google-docs-mcp` is named `google-docs-personal` (id and
   token kept), accounts `google-docs/personal` and `google-docs/cf`. Both stay on the
   gateway, so no bundle picks between them per folder. Done.
5. The registration side fix: when a server's metadata leaves `none` out of
   `token_endpoint_auth_methods_supported`, dynamic registration asks for a confidential
   client (`client_secret_post`, else `client_secret_basic`). The issued secret is kept in
   the vaulted OAuth state and sent on the code exchange and every refresh. Done.

## Decisions

- Decided: personal is the default outside bound folders; direct entries go to Claude Code
  only for now.
