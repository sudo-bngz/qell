# Cody, the companion

Cody is a small round fellow with a face who floats over the window. He
watches you work, makes faces, and — through the LLM you choose — comments
on your code, cracks a joke, and answers questions. Think Clippy, but he
can read Go.

He is **off by default**. **Cody: Summon or Dismiss** in the command
palette brings him in (and sends him away); Qell remembers.

## Living with him

- **Drag him** anywhere in the window; he stays where you leave him.
- **Click him** to ask something. Type and press `Enter`; an empty question
  means *what do you think of this code?*. `Esc` closes the box.
- **Click a bubble** to close it; it goes by itself after a moment.
- **Right-click** him for *What do you think of this code?*, quiet mode,
  and *Dismiss Cody*.

## His face

The face is drawn by Qell and needs no LLM:

| | |
|---|---|
| happy | your tests pass, or the errors in the file are gone |
| worried | tests fail, or errors appear in the file in front of you |
| proud | you just committed |
| surprised | you pick him up, or wake him |
| sleepy | nothing typed or clicked for three minutes |
| thinking | he is waiting for the LLM |

His eyes follow the pointer, and he blinks.

## When he speaks

Cody never talks on a timer. He may make **one short remark** when
something happens — you **save** a file, a **test run** ends, you
**commit**, a **command finishes in Qell's terminal** — and at most once
every five minutes (`every_minutes`).
**Quiet mode** (*Cody: Toggle Quiet Mode*) keeps the faces and stops the
remarks: he then speaks only when you ask.

## What he sees, and which LLM

For a remark or an answer, Cody sends the LLM a short prompt with what
happened and **up to 80 lines around your cursor** (or your selection) of
the open file, with its name. Files that look like secrets — `.env`,
`*.tfvars`, `*.tfstate`, keys and certificates, names containing *secret*
or *credential* — are never sent. Nothing else leaves the editor, and
nothing at all while he is dismissed.

For a terminal command he gets the command line (secrets masked, as in
the [daily log](journal.md)), its folder, how long it took and whether it
failed — not its output. `ls`, `cd` and the like are passed over. This
uses the daily log's shell integration, so it works in the zsh or bash
Qell starts; `commands = false` turns it off.

He talks through a command that reads a prompt and prints an answer; with
none of his own, he borrows the [daily log](journal.md)'s (its `command`,
else its API key). A local model keeps everything on your machine.

```toml
[companion]
enabled = true              # show Cody
quiet = false               # true: he speaks only when asked
every_minutes = 5           # at most one unprompted remark in this long
command = "ollama run llama3.1"   # or "claude -p"; empty: the daily log's
model = ""                  # with the daily log's API key: the model; empty: the daily log's
language = "English"        # the language he speaks: "Français", "Español"… any
humor = "balanced"          # "calm", "balanced" or "playful"
style = ""                  # anything else, in your words: "blunt", "tutoie-moi"…
commands = true             # he may remark on the commands you run in the terminal
```

All of it is in **Settings → Cody** too: his language (pick one or type
any), his humour — *Calm* puts a useful word before a joke, *Playful*
loves puns and light teasing, *Balanced* is both — a free *Style* line,
how often he may speak, and the LLM and model he talks through.

## Fixing code

He changes code only when you ask, and only once you agree:

- **Fix this code** in his menu (right-click him) looks at the code around
  the cursor and the problems reported in it.
- A question that starts with **fix** says what to change: *fix the
  rounding in Total*, *fix: handle an empty cart*.
- After a save, or tests that fail, while the file has errors, his bubble
  shows **Fix it?**.

He proposes one small change, a few lines, and says what and why in his
bubble. **Do it** and he flies to the line, the old lines light up and go,
and he types the new ones. **No thanks** and he leaves it.

- One undo (⌘Z) puts everything back as it was.
- A key or a click while he works finishes the change at once.
- If the code changed since he read it, he leaves it alone and says so.
- Nothing is saved for you: the file shows as modified, as when you type.

He uses the same LLM as for his remarks; without one he says what to set.

## Talking to him from the terminal

In a terminal of Qell (zsh or bash), `cody` asks him a question; his
answer prints right there, and shows in his bubble too:

```sh
cody how do I run only the cart tests?
cody what does api/cart.go do?          # files you name are read (first 300 lines)
terraform plan | cody what will this change?
go test ./... 2>&1 | cody why does TestTotal fail?
```

He sees what you pipe in (up to 40 KB), the files the question names
(never `.env`, keys or `.tfvars`), and the code in front of you in the
editor. His answers there can be longer than in his bubble — up to about
150 words, a command on a line of its own. The question waits up to three
minutes; Ctrl+C gives up. It needs the daily log's shell integration (on by
default), which defines `cody` in the shells Qell starts, and an LLM (the
same as his remarks). Questions to Cody are not counted in your daily log.

With no LLM configured, Cody still makes faces, and tells you how to give
him one when you ask him something.
