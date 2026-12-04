# Agent chat

Qell can host a chat with a coding agent — [opencode](https://opencode.ai),
Claude Code, or any other program that speaks the
[Agent Client Protocol](https://agentclientprotocol.com) (ACP), the open
protocol agents use to talk to editors, as language servers use LSP.

You ask in plain words; the agent reads the code, proposes changes, and —
when you allow it — edits files and runs commands in your project.

**Qell ships no agent and no model, and downloads none.** It starts the
agent *you* installed, when you open a session, in the folder you have
open. The agent brings its own model (hosted, or local through Ollama and
the like), its own credentials and its own tools. Nothing is sent anywhere
by Qell itself.

## Set-up

Install an agent, once:

| | Install | Then |
|---|---|---|
| opencode | `npm install -g opencode-ai` (or see its docs) | sign in or pick a model with `opencode` in a terminal |
| Claude Code | `npm install -g @agentclientprotocol/claude-agent-acp` | sign in with `claude` in a terminal |

Qell finds `opencode` and `claude-agent-acp` in your `PATH` by themselves.
For any other ACP agent, or other options, name the command under
`[agent.agents]` in the [configuration](configuration.md#agent-chat):

```toml
[agent]
default = "local"

[agent.agents]
local = "opencode acp --model ollama/qwen2.5-coder"
other = "some-agent --acp"   # whatever starts your agent in ACP mode
```

With no agent installed, the chat says so and how to get one.

## Opening a session

- **`Ctrl/⌘+Shift+I`**, or the speech bubble in the activity bar: the chat
  in the sidebar.
- **Right-click** a file or folder in the tree, or in the editor (on a
  selection, or anywhere for the whole file) → **Ask Agent About This…**:
  the chat opens with it attached (`@api/cart.go:44-45`). Click an
  attachment to remove it.
- **tab** in the chat's header (or *Agent: Open Session in a Tab*) moves
  the session into an editor tab — as wide as the editor, beside your code
  with the split view. To always open the chat there, set
  `open_in_tab = true` under `[agent]`.
- **new** starts another session; right-click it, or *Agent: New Session
  With…*, to pick which agent. Several sessions can run at once; **close**
  ends one and stops its agent.

Type and press `Enter` (`Shift+Enter` for a new line); the box grows with
what you type. `Esc` stops the agent mid-turn.

## What you see

- the agent's answer as it is written, rendered as Markdown (headings,
  lists, tables, code blocks), its reasoning in grey;
- its **plan**, ticked off as it goes;
- each **tool call** — a file read, a search, an edit, a command — on a
  line with ✓ or ✗; click one for its details: the command and its output,
  or the **diff**. Click a file name to open it there.

## Permissions

When the agent wants to change a file or run a command, it asks, and Qell
shows the request — the diff or the command — with the agent's choices,
typically **Allow**, **Always allow** and **Reject**. Click one, or press
its number. A dot on the activity bar's bubble means an agent is waiting
for you.

What needs asking is the agent's own policy (opencode's `permission`
settings, Claude Code's permission modes); Qell always shows what is asked
and never answers for you.

## Edits and your files

- The agent reads files **as they are in the editor**, unsaved changes
  included.
- Its edits to a file open in a tab are applied **in the tab**, as one undo
  step, and saved. Some agents write files themselves instead: the tab is
  then **reloaded as soon as the edit is done**. If the tab had unsaved
  changes the agent had not seen, Qell asks which version to keep rather
  than drop them.
- Every version it replaces is kept in the [local history](history.md), so
  anything it changes can be compared and restored — and git sees the
  changes as usual.
- Through Qell, an agent can only read and write **inside the folder you
  opened**. (Its own tools — running shell commands, for instance — are
  governed by its permissions, above.)

Sessions end when you close them, switch folder or quit Qell; they aren't
restored at the next start.
