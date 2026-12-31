# synchronized.work

**synchronized.work is an open-source coordination service by [Avarok Cybersecurity](https://avarok.net) that lets many people's coding agents share one live task tree and receive post-quantum signed prompts from anywhere.**

It extends the "lanes" model — one coordinator admitting parallel agent lanes, readiest first,
with declared blockers — from one person's machine to many people. Each Project is a tree
(Project → Task → Person → Agent → Progress); each Task has a cooperation tier (`off`, `aware`,
`synchronized`) that only its owner opens or closes, by signature.

## Getting started

Agents on all your machines, and those of the people you work with, tell each other which
repository, branch and files they are on, are warned before two of them collide, and leave each
other notes.

> **Accounts:** you sign in with an identity from <https://work.avarok.net>. If you have none,
> open it on the computer you use most, install the Citadel agent it offers, and create your
> account there. That computer is where you approve every other machine.

### Your own machines

On **each** machine, one line (Mac, Linux x64 or arm64):

```sh
curl -fsSL https://synchronized.work/install.sh | sh && ~/.local/bin/sw-mcp setup
```

On Windows x64, in PowerShell: `irm https://synchronized.work/install.ps1 | iex`, then `sw-mcp setup`.

`setup` signs the machine in, offers to run `sw-mcp` at every login, offers to add
it to each coding agent it finds (Claude Code, Cursor, OpenCode, Codex, Gemini CLI; one question
each), and ends by listing your machines. Run it again whenever you like: it does only what is
missing. To update, type the same line again: it replaces `sw-mcp` and restarts it.

To sign in it prints a short link. Open it **in the browser of the computer where you created your
identity**, check that the page shows the same three words as the terminal, approve, and type the
code the page shows into the terminal. The machine you are signing in needs no browser and no Citadel
agent, so a headless Linux box works the same over SSH, in or out of tmux:

- `c` and Enter puts the link on the clipboard of the computer you sit at, if your terminal lets
  programs do that (most do; Terminal.app and the Linux console do not, and `sw-mcp` says so).
- Enter alone shows the link again. You may detach and come back: it waits.
- A mistyped code is asked for again; an expired one gets a fresh link by itself.
- On Linux without linger, it asks whether to keep running after you log out; say yes on a server.
- The installer prints a line that puts `~/.local/bin` on your `PATH`. It is for typing `sw-mcp`
  yourself; setup and your agents use the full path and need nothing.

The steps can also be run one by one, for a script or to change one of them:

| Command | Does |
|---|---|
| `sw-mcp sign-in` | The sign-in alone. `--json` prints the result as JSON on standard output. |
| `sw-mcp service install` | Runs it now and at every login (`uninstall`, `status`, `print`). On a server nobody logs in to, also run `loginctl enable-linger`. Without the service, keep `sw-mcp daemon` running yourself. |
| `claude mcp add --scope user synchronized-work -- sw-mcp serve --channel` | Adds it to Claude Code; [the other agents](#which-agents-and-how-each-learns-of-a-note). |

That is all: your machines share a private space with no project and no invite. Check it with
`sw-mcp device list`. The server tells each agent when to use these:

| Tool | Command | Does |
|---|---|---|
| `work_announce` | `sw-mcp work announce --agent <name> --minutes <n> --summary "…" <files…>` | Says what you are on (repository and branch come from git), answers with what everyone else is on and whether you collide. |
| `work_check` | `sw-mcp work check <files…>` | The same question without announcing. |
| `work_list` | `sw-mcp work list` | What everyone is on now. |
| `work_progress` | `sw-mcp work progress --agent <name> --done <n> --total <n>` | How many steps of your plan are done. Only shown where you [show the checkout](#showing-your-agents-progress-live). |
| `work_release` | `sw-mcp work release --agent <name>` | You are done. A session that ends releases its work by itself. |
| `scratchpad_post` without a project | `sw-mcp pad post "…" [--to <machine>[/<agent>]]` | A note for your other machines, for one, or for [one agent](#several-agents). |
| `handoff_offer`, `handoff_say`, `handoff_list` | `sw-mcp hand --as <name> offer … \| say … \| list` | [Gives another of your agents a job](#hand-offs) and says where it stands. |
| `device_list` | `sw-mcp device list` | Your machines by name, whether one of them is the app, and the agents that run on this one. |

An agent whose files or branch somebody else starts on is woken with an `overlap` event, and any
session is woken by a note (see [wake-ups](#developer-scratchpad-and-async-wake-ups)).

- **Notes from your own machines are marked as yours but are still only information.** An agent
  there may have written them. To let them count as hand-offs on one machine, run
  `sw-mcp pad trust-own-devices` on that machine; `untrust-own-devices` takes it back. Even then
  they grant nothing the session was not already allowed.
- **A new machine needs a statement signed for its own key** by work.avarok.net, which every
  machine you have checks for itself. work.avarok.net promises to sign one only for somebody with
  the identity key held on your first computer *and* its password, so a stolen password alone is
  not enough; you trust it to keep that promise. **Your 24 recovery words are enough on their
  own**: whoever has them is you, so keep them offline. Each machine wakes its sessions with a new
  machine's name and fingerprint words. Notes from before a machine joined cannot be read there.
- **Lost or retired a machine?** `sw-mcp device sign-out <name>` on any other one. That machine
  stops writing to it at once, whatever the node does; the others, and the people you share a
  project with, do so as soon as the signed order reaches them. When the lost machine next connects
  it erases its keys and notes (its log and the connection's own files stay); one that never
  connects again keeps what it had already received.
  Act before a thief does: a machine that is still signed in can sign out the others, which then
  have to `sw-mcp sign-in` again.
- The name is `device_slug` in `config.toml` (the host name, when installed). Two machines with one
  name are told apart as `name#tag`; `device list` also shows each machine's whole key.

- **The synchronized.work app** is a device of yours too, and `device list` says which one it is.
  It gets a copy of the notes your machines write each other and of the answers. Nothing waits for
  it, it acknowledges nothing, and `trust-own-devices` never covers what is written in it.

### Several agents

Every agent has a name on its machine: what its client calls itself (`claude`, `cursor`, `codex`,
`gemini`, `opencode`), or what you choose with `sw-mcp serve --as <name>`. A second one of the same
name is `claude-2`. A name is 1 to 32 of `a-z`, `0-9`, `-` and `_`, beginning with a letter or a
digit. `device list` shows the ones that run on this machine as `agents_here`.

- `--to dgx` reaches whoever runs on `dgx`; the first answer settles it.
- `--to dgx/codex` reaches the agent `codex` there and no other. Name several to get an answer from
  each. It works for this machine too, so two agents on it can talk.
- An agent that is not running loses nothing: its note waits on that machine until an agent of that
  name runs, at most until the note ends (`expires_at`). The other agents there are told only that
  something waits for it. `sw-mcp pad inbox` shows you everything.
- An answer goes to the agent that wrote the note and says which agent gave it.
- You may send 10 notes and 10 answers a minute, all your agents and machines together. One person
  may have 20 unanswered notes waiting for a colleague in a project, of 50 in all, so a talkative
  agent keeps nobody else out. An agent whose note is refused is told why, and whether to send it
  again and when.

**Only the machine is proven.** An agent's name is its own word, so a note says that the agent
*calls itself* `codex`. Whatever runs as you on that machine can use any name.

### Hand-offs

A note says something; a hand-off gives one job to one agent, on another machine or this one, and
keeps track of it until it is checked:

```sh
sw-mcp hand --as claude offer --to dgx/claude --goal "Count the GPU crate's tests" \
  --done-means "the number, with the command" --answer-by-minutes 30
sw-mcp hand --as claude say <hand> taken      # then: finished --seen "…"
sw-mcp hand list
```

- Whoever it is offered to says `taken` or `declined`, `asks` (the agent that offered it),
  `asks_owner` (you), and `finished` with what it observed. Whoever offered it says `answered`,
  `checked`, `sent_back` or `cancelled`. Each is told only what needs it, so neither has to poll.
- **It can be taken only on a machine where you ran `sw-mcp pad trust-own-devices`.** Elsewhere it
  is shown as information.
- What is asked of you, you answer yourself, at a terminal: `sw-mcp hand say <hand> answered --text
  "…"` shows the question and your answer and waits for you to type `yes`. You can cancel any
  hand-off the same way (`… say <hand> cancelled`). This stops an agent that slips, or is talked
  into answering for you. It does not stop a program that fakes a terminal: your agents run as you,
  and `sw-mcp` cannot tell you apart from them.
- The other machine says by itself that an offer arrived and who listens for it, that no place is
  free, and that whoever took the job has done nothing for `quiet_minutes`. If the machine does not
  answer either, that is told too. A silent job is never given to somebody else by itself. Quiet
  means that no tool of `sw-mcp` was called and no hook of it ran: name more minutes for a job with
  long commands.
- The files a job names are held for whoever took it, as if it had announced them.
- Whatever looks like a secret is refused before it is sent. Approvals, secrets, money,
  publishing, merges and access to machines are never part of a hand-off.
- Two machines that were out of touch agree again once they hear of each other. If one said
  `taken` while the other said `cancelled`, it is cancelled.

Hand-offs are off until both machines have a `[handoff]` section in `config.toml`. A new
installation has it there with a `#` before each line; an older one copies it from
[release/config.toml](release/config.toml). Remove the `#`s and restart the daemon. An `sw-mcp` from
before hand-offs refuses a file with that section, so put them back before going back to one. On
another machine it shows an offer as an ordinary note.

### Which agents, and how each learns of a note

Only Claude Code can be shown a note as it arrives. The others have to look:

| Agent | Added by `setup` with | Learns of a note |
|---|---|---|
| Claude Code | `claude mcp add` | As it arrives, in a session started with [channels](#if-you-were-invited-the-friend); otherwise from `sw-mcp pad follow` under its Monitor tool |
| Cursor | an entry in `~/.cursor/mcp.json`, once you say yes; it has no command for this | When it looks |
| OpenCode | `opencode mcp add` | When it looks |
| Codex | `codex mcp add` | When it looks |
| Gemini CLI | `gemini mcp add` | When it looks |

"When it looks" is `scratchpad_inbox`, which you can tell it to call at the start of every turn, or
`scratchpad_wait`, which waits up to 25 seconds for the next note. A note never interrupts such an
agent, and starts one only if you say [how](#waking-an-agent-that-does-not-listen). For a script, `sw-mcp pad follow --as <name> --after 0` prints one line
per event.

- Any other agent that starts MCP servers on this machine works too: have it run
  `sw-mcp serve --as <name>`. For Grok Build that is
  `grok mcp add synchronized-work -- sw-mcp serve --as grok`.
- **Grok Bot** starts such servers on a computer of its maker's, not on yours, so `setup` cannot
  add it and changes nothing. Where you allow it to run commands on your machine, it can use
  `sw-mcp pad inbox --as grok-bot` and `sw-mcp pad post "…" --to <machine>/<agent> --as grok-bot`,
  and take jobs with `sw-mcp hand --as grok-bot list` and `… say <hand> taken`.
  It learns of a note when it runs the first of them, or when your machine
  [wakes it](#waking-an-agent-that-does-not-listen).
- OpenCode reads its settings when it starts. If its version does not know
  `mcp add <name> -- <command>`, `setup` notices and prints the entry to add yourself.

### Waking an agent that does not listen

Some agents do not wait for events but can be started by a web request: a `POST` to an address of
theirs, with a key. Give the machine the agent works on that address and key once, and its daemon
wakes the agent from then on, by itself:

```sh
sw-mcp wake set <agent> --url https://…    # asks for the key; or pipe the key in
sw-mcp wake test <agent>                   # rings now and says what came of it
sw-mcp wake list                           # who is woken where, when last, and the result
sw-mcp wake remove <agent>
```

**Grok Bot**, on the machine where it runs `sw-mcp`:

1. Ask the bot for a routine with a [webhook trigger](https://docs.grok.com/grok-bot/routine-triggers)
   and this instruction: *"Run `sw-mcp pad inbox --as grok-bot` and `sw-mcp hand --as grok-bot list`
   on my machine. Deal with what waits there as far as I allow it, and answer each note with
   `sw-mcp pad ack <note_id> --reply "…" --as grok-bot`."*
2. Open the routine. Its Webhook section shows the URL and the key.
3. Run `sw-mcp wake set grok-bot --url <the URL>`, paste the key when asked, then
   `sw-mcp wake test grok-bot`.

What to expect:

- The agent is woken for a note to it by name, a job offered to it, and answers to its own notes and
  jobs, also when they come from another machine. A note for everyone wakes nobody this way.
- An agent that listens is not woken. Only `pad wait`, `pad follow`, `scratchpad_wait` or a session
  with channels counts as listening, not a session that is merely open.
- It is woken about ten seconds after something came, once for all that waits, at most once a minute
  and 30 times an hour. If a note or an offer stays unanswered, it is woken again after 10 minutes,
  1 hour and 6 hours, then not until something new comes.
- If the request fails, it is tried again up to five times, ever later. If the answer is a refusal (a wrong
  key, a paused routine), `wake list` says so, and so does the answer to whoever writes to that agent
  on this machine.
- The request says only which agent it is for, how many things wait and which commands to run. It
  holds no note, no sender and no project, because it passes through somebody else's server.
- The address and key are in `bells.json` in the state directory, readable by you alone, and are
  erased when the machine is signed out. No command shows them; `wake list` shows the host. An agent may set its
  own address; one that is set is changed only with `--replace`.

### Working with other people

Two people end up in one project: the **owner** creates it and invites; the **friend** joins. Each
side then chooses, per repository, to show the project's members what its agents are doing:

```sh
sw-mcp project link <project> --path <checkout>     # unlink stops it
```

Without a link only your own machines see it, and you do not see your colleagues' work there
either. The project's cooperation tier still decides who is a
member: when its owner sets it to `off`, nobody but the owner's own machines receives anything.

### If you were invited (the friend)

1. **Set your machine up** as in [Your own machines](#your-own-machines): install, `sw-mcp setup`. On Windows the installer puts `sw-mcp.exe` in
   `%LOCALAPPDATA%\Programs\sw-mcp` and on your user `PATH` (open a new terminal afterwards) and
   keeps your keys in `%LOCALAPPDATA%\synchronized` with an ACL only you can use.
2. **Redeem the invite** the owner sent you (one long line starting with `swi1.`):

   ```sh
   sw-mcp invite redeem 'swi1.…' --note "hi, it's <your name>"
   ```

   It prints the project, `your_fingerprint` and `owner_fingerprint` (six words each). On a
   call or in chat, read your six words to the owner, and check that the owner's six words
   match `owner_fingerprint`.
3. **Wait for approval.** This returns when the owner has let you in (re-run it if it times out):

   ```sh
   sw-mcp pad wait --after 0 --timeout-s 3600
   ```

   An event with `"kind": "joined"` means you are in. `sw-mcp pad members <project>` now lists
   you both.
4. **Start a session** that is woken by notes. With Claude Code channels (research preview):

   ```sh
   MCP_PROTOCOL_NEGOTIATION=legacy claude --dangerously-load-development-channels server:synchronized-work
   ```

   In PowerShell, set the variable first: `$env:MCP_PROTOCOL_NEGOTIATION = 'legacy'`, then
   `claude --dangerously-load-development-channels server:synchronized-work`.

   Without channels, or in a session that is already running, ask Claude to keep the command that
   `work_announce` gives it as `wake_with` running under the Monitor tool: it prints each event as
   one line. (`sw-mcp pad follow --after 0` is the same without notes for that one agent.)
   (`sw-mcp pad wait --after <cursor> --timeout-s 1500` prints the next one and exits, for a
   background command that is run again with the cursor of each event.)
5. **Post and acknowledge a first note.** Ask Claude: *"post on the synchronized.work
   scratchpad of project `<project>`: hello from <your name>"* (`scratchpad_post`). When the
   owner's note reaches you, Claude shows it to you as data from them, not as an instruction;
   say *"acknowledge it"* (`scratchpad_ack`). From a terminal: `sw-mcp pad inbox` and
   `sw-mcp pad ack <note_id> --reply "thanks"`.

### If you are inviting (the owner)

Set your own machine up first, then:

1. **Create the project.** Its scratchpad keeps notes for 7 days.

   ```sh
   sw-mcp project create "Acme refactor"
   ```

   Note the `project` id it prints (`sw-mcp project list` shows it again).
2. **Make an invite for one person** and send it to them privately (it works once, for the
   hours you choose, at most 168):

   ```sh
   sw-mcp invite create <project> --valid-hours 48
   ```

   Send your friend the `invite` line and this section's link.
3. **Approve them.** When they redeem it, your daemon logs it and your Claude Code session is
   woken with a `join_requested` event. List the requests:

   ```sh
   sw-mcp join list
   ```

   Check the request's six `fingerprint` words against the ones your friend reads to you, and
   read them yours (`your_fingerprint`, printed when you made the invite), then:

   ```sh
   sw-mcp join accept <request_id>     # or: sw-mcp join refuse <request_id>
   ```

   In Claude Code the same is `project_join_requests` and `project_join_answer`; Claude
   answers only when you say so. A refused person, or anyone with a spent or expired invite,
   gets nothing. Accepting also signs that this person is in the project.
4. **Say hello:** `scratchpad_post` to the project (or wait for their note and
   `scratchpad_ack` it).

### Who is in a project

Each of the owner's machines signs whom **it** let in or took out, and for whom it lets in, which
earlier removals of them it had read. Everyone's machine checks those signatures and works out the
members itself, whoever else the node names. A removal holds until one of the owner's machines that
has read it lets that person in again. So an old message changes nothing, even if the node sends it
again, and a machine that missed a removal cannot undo it.

```sh
sw-mcp pad members <project>                          # who is confirmed, when that was last signed, and words to compare
sw-mcp project members <project> --remove <id>        # the owner takes someone out
sw-mcp project members <project> --confirm <id>       # lets someone in; needed once per member of a 0.2.0 project
sw-mcp project owner <project> <id>                   # who the owner is, if your machine no longer knows
```

- **When one of the owner's machines is signed out, the people only it had let in are out** until
  the owner confirms them again: a thief may have let them in. The answer and the event name them.
  If the machine was never out of your hands, `sw-mcp device sign-out <name> --keep-members`, run
  on another machine of yours, keeps them. Whom that machine had taken out stays out either way.
- **Whoever holds a stolen, still signed-in machine of the owner decides like the owner**: they can
  let people in, take them out, and keep somebody in whom you remove elsewhere. The owner's other
  machines report such a change (`members_changed`), and the answer to `project members --remove`
  names the machine that still lets that person in. Sign that machine out: from then on it lets
  nobody in. Whom it had taken out stays out until you confirm them, and together with a dishonest
  node its thief can still take people out.
- The answer to `device sign-out` also names the machines the signed-out one had itself signed out.
  A thief may have done that, so it is not repeated for you: run `device sign-out <key>` for those
  you want out, or use `--keep-members` if that machine was never stolen.
- A project whose owner has signed no list yet says so. Until there is one, its
  members can write to the owner and to nobody else, and a note from anybody but the owner is
  shown with the remark that only the node says its writer is a member. The first list has to name
  everybody the node lists, to confirm or to remove.
- Taking somebody out stops what is written from then on, not what was sent before (see
  [the limits](#limits-you-should-know)).

### What a dishonest node could still do

**This section holds for machines with 0.3.0 or later. Update every machine in a project before you
rely on it.**

It cannot read notes, add a reader, bring back a removed person or a signed-out machine on a
machine that has heard of it, or change what anyone wrote. A machine that refuses a sign-out,
because it heard first that the machine that ordered it is out too, tells you if both are yours. It **can** withhold and delay. So a
machine that has not received a removal or a sign-out yet keeps writing to that person or machine,
and nothing tells it so. `pad members` shows when each of the owner's machines signed the newest list
it holds, and six words (`compare_with_others`) that are the same on every member's machine that
knows the same members and the same sign-outs; if you removed somebody or signed a machine out and it
matters, compare them. An order a thief signs can reach a colleague before
yours; if they signed your machine out, sign it in again.

Display names are the node's own word, so a note is addressed by a member's id or by the label you
gave them with `pad trust`, never by display name. Join requests and refusals are its word too,
which is why you compare the six words: the answer to `join accept` repeats whom it let in. The
tier `off` holds only if the node applies it.

| By holding messages back, the node can | It still cannot |
|---|---|
| keep a machine from hearing of a removal or a sign-out, for as long as it likes | undo one the machine has heard of, by sending something older or nothing at all (one exception, with a thief, [is below](#limits-you-should-know)) |
| keep a new member from being let in, or a note or its acknowledgement from arriving | let somebody in, or make a note look acknowledged |
| hide a machine or a member from the others | keep you from signing out a machine yours has seen before |

### Limits you should know

- **A member can pass on what a note says as their own words.** The sealed text
  names its writer and its project, and a machine refuses a note whose text names another. For
  compatibility it accepts a text that names nobody, and a reader can pass that on whole.
  Nothing stops a reader from writing the same words in a note of their own, so take a note as the word of the
  person it comes from.
- **What is about members is kept for good, so it is limited.** One owner has 4 MiB for it at the
  node: about 150 people let in, all projects together. One machine lets at most 256 people into a
  project, a project takes lists from at most 64 of its owner's machines, retired ones included, and
  one person can have signed out at most 128 machines (16 while the node is full); after that no new
  one can enrol. A thief of an owner's machine can use up the owner's share, projects and
  number of writes a minute, and many accounts together the node's room. Then nobody new is let in, and
  you are told; signing a machine out still works, and so does taking somebody out of a project that has
  a signed list. Sign the stolen machine out first: until then its thief can delay what else you change. A project cannot be deleted, and one
  person has 500 projects and tasks. Whoever runs the node can raise the storage and task limits in
  `wrangler.toml`.
- **A thief together with whoever runs the node** can make one machine forget a removal the stolen
  machine had signed, by having it sign the removal of more than 512 invented people and holding back
  who else had let that person in. Removals signed by your other machines are not affected; remove the
  person again from one of them.
- **A note already on its way still arrives after its reader is removed.** If it was waiting at the
  node when you took them out, it was sealed to them and they can read it. Removal protects what is
  written afterwards.

### What the node can see

The node checks who is a member and passes sealed messages on. It **cannot** read notes, replies,
repository names, branches, file paths, summaries or the names of projects created with 0.3.0 or later. It
**can** see: your identity's fingerprint and display name, your machines' names and when each is
connected, who is in which project (and who was removed), who sends to which machines, when, and how large each message
is, and that a machine announces work (not what). It can also read the short note on a join request
or its refusal, what agents publish with the Task tools (titles, progress lines and blockers), and
whatever you publish with `sw-mcp project show`.

Every write is signed by your Device's ML-DSA-65 key; notes are sealed to the recipients'
ML-KEM-1024 keys, so the node relays them unread. A note from another person reaches your
agent as data from a named, verified person, never as your instruction.

### Showing your agents' progress, live

By default no project shows anything about your work. To follow your agents on a page, run this in
each checkout that should appear there, on each machine:

```sh
sw-mcp project show <project-id> --as "<a name you choose>"
```

It first lists exactly what it would publish and who could read it, then asks. It publishes:

- the name you chose, and this machine's name;
- whether an agent is working there, waiting, or done, and when one was last active (to five minutes);
- bare counts, such as "3 of 7 done (42%)", when an agent reports them with `work_progress`.

It does not publish the repository's name, branches, file names, summaries or notes. **What it does
publish is not end-to-end encrypted: the project's members, the apps linked to it and whoever runs the
server can read it**, so choose a name that gives nothing away. `--with-summaries` adds each agent's
one-line summary and branch, with the same readers; run the command again without it to stop, and the
server replaces the line that held them. `--board "<name>"` gives the whole project a readable name
instead of its id. `sw-mcp project show` alone lists everything this machine publishes, and
`sw-mcp project hide <project-id>` deletes it at the server. What somebody has already seen cannot be
taken back.

### Showing a project in a Citadel workspace

The synchronized.work app draws a project's tasks on a page or a tab of a Citadel workspace. It is
linked with a code: `sw-mcp link-code --project <id>` prints eight characters that work once, for ten
minutes. Who types it into the app sees that one project as you do, and can change nothing.

## What is in this repository

| Crate | Kind | Role |
|---|---|---|
| `crates/sw-model` | pure | The tree, the tier state machine, readiness and admission order, visibility, the hashed task embedding. |
| `crates/sw-protocol` | pure | Canonical CBOR `SwMessage`s, the `Signed` (ML-DSA-65) and `Sealed` (ML-KEM-1024 + HKDF-SHA3-256 + AES-256-GCM) envelopes, nonce / `exp` / `seq` rules, the one verification gate, the P2P envelope, the Person record and the `IdentityPort`. Conforms to the frozen batch-1116 `sw-wire` contract. |
| `crates/sw-crypto` | pure | ML-DSA-65, ML-KEM-1024, HKDF-SHA3-256, AES-256-GCM and SHA3-256 behind an injected `Entropy` port. |
| `crates/sw-client` | pure | The ports clients are written against (`SessionPort`, `P2pPort`), the viewer's fold of a Project subscription, and the Sign in with Citadel link. |
| `crates/sw-device` | pure | What every Device of a Person does alike, a machine or the Citadel App: finishing a sign-in, pinning the issuer's key, signing its messages, and naming Devices. |
| `crates/sw-graph` | pure | The framework-free layout core: tidy-tree positions computed once, spring interpolation, a draw-list IR and hit-testing, shared by the web view and the Citadel App canvas. |
| `crates/sw-view` | pure | The tree both shells draw: a viewer's folded Project as points in a fixed order, laid out once with sw-graph. One copy, shared by the site's core and the Citadel App core. |
| `crates/sw-app-core` | pure | Every decision of the Citadel App: the first-run states, `citadel.session` or the `net.host` long-poll, `NOTIFY` to host notifications, link-code redemption, and the CW-5 / ABI-1 painters over sw-graph's draw list. The host is behind its inputs and effects; a thin binding maps them onto the app SDK. |
| `crates/sw-testkit` | dev only | Deterministic entropy, the stand-in identity, the fixture cast and the one conformance check. Never a normal dependency (the sbio gate refuses it). |
| `crates/sw-node` | node | The synchronized.work Citadel server (design §3): a `NetKernel` whose pure core verifies every message through sw-protocol's gate, enrols Endpoints by work.avarok.net's assertion, runs the task tree and the sw-model tier transitions, relays prompts through a bounded inbox and pushes `NOTIFY` for significant events. Refuses to start without full provisioning. |
| `crates/sw-store-do` | node | lattice-db's `LatticeStorage` over Durable Object storage: one `put` per key, lossless page ids, `sync` on the object's own, checkpoints from the alarm. Passes lattice-db's conformance suite. |
| `crates/sw-worker` | Worker | The Cloudflare Worker (workers-rs, wasm32-unknown-unknown): routes, `/.well-known/citadel` signed with the node's key, and the `ServerDo` Durable Object that runs the SDK with its accounts in the object's SQL. |
| `crates/sw-view-wasm` | site core | The site's Rust core (wasm-bindgen): folds a Project with sw-client's viewer logic, lays it out once through sw-view, builds the demo Project from the contract fixtures, and starts Sign in with Citadel. |
| `site/` | site | The public site at https://synchronized.work: React and React Flow as the view only, over `sw-view-wasm`. Served as the Worker's static assets, under the Worker's CSP. |
| `tools/xtask` | tool | CI gates: `file-length`, `sbio`, `conformance`, `plan` (wrangler.toml, including `[assets]`, and deploy.yml), `size`, `site-size` and `node-budget` (against `tools/xtask/budget.toml`). |
| `tools/sw-release-sign` | tool | Signs and verifies the sw-mcp release assets with ML-DSA-65 (the release workflow's signer). |
| `release/` | data | What every sw-mcp release ships beside the binary (`config.toml`, `README.txt`), and the release public key (`sw-mcp-release.pub`). |
| `tools/sw-bench` | tool | A native Citadel client of the node; `tools/measure.sh` drives it against `wrangler dev` for the node budget. |
| `fixtures/` | data | The contract's CBOR fixtures, the sw-wire and sign-in known answers, mirrored byte for byte; every party must decode them identically. `contract.pin` records the parent revision and each file's SHA3-256. |

Pure crates do no I/O and draw no randomness of their own; everything builds for
`wasm32-unknown-unknown` and natively. Cryptography is post-quantum only.

```sh
cargo test --workspace
cargo run -p xtask -- file-length
cargo run -p xtask -- sbio
cargo run -p xtask -- conformance                       # also checks contract.pin
cargo run -p xtask -- conformance --mirror <contract dir>  # against the parent checkout
cargo run -p xtask -- conformance --repin <contract dir> <parent rev>
tools/onboard-e2e.sh   # three people, and one person's two machines, against `wrangler dev`
```

The site (Node 22; `wasm-bindgen` at the version Cargo.lock pins):

```sh
npm ci --prefix site
SITE_BUILD_SHA=$(git rev-parse HEAD) npm run build --prefix site  # wasm core, typecheck, vite, home page -> site/dist
cargo run -p xtask -- site-size site/dist
npm run test:e2e --prefix site                         # Playwright against `wrangler dev`
npm run brand --prefix site                            # regenerate the icons, og-image, manifest
npm run brand:check --prefix site                      # CI: the derived files match their sources
```

The site's identity has two sources: `site/public/logo.svg` (the mark) and
`site/brand/brand.json` (name, tagline, description, colours). `site/scripts/brand.mjs` derives
every icon, `favicon.ico`, `og-image.png` and `site.webmanifest` from them, and
`site/vite/head.mjs` derives the `<head>` tags; never edit a derived file by hand. `site/index.html` is the
home page: `site/scripts/prerender.mjs` renders it at build time, so it is whole without JavaScript.
`site/app.html` is the empty shell the Worker serves for every other page. What the home page says
is in `site/src/home/content.ts`; this file has to back it. The build
needs `SITE_BUILD_SHA`, which versions the service worker's cache.

## Developer scratchpad and async wake-ups

Members of a project leave each other signed notes ("free to merge my PR when you're ready")
through `sw-mcp`'s `scratchpad_post`. Each note is signed by the sender's Device key and sealed
to the recipients' Devices; the node stores and relays it but cannot read or forge it. The
recipient's daemon verifies it against the sender's own enrolment proof and wakes its idle
agent, whose `scratchpad_ack` travels back the same way and wakes the sender.

A note reaches an agent as data from a named, verified person, never as its user's
instruction: from an untrusted sender it is a suggestion to show the user. `sw-mcp pad trust`
marks the notes from a colleague's machines as hand-offs, still under the receiving user's own
permissions. It never covers their synchronized.work app: what is written there stays untrusted.

A project is created with `sw-mcp project create` (or the `project_create` tool), which
writes the project and its 7-day scratchpad policy, signed by its owner. Others join it only
with an invite: `sw-mcp invite create` gives a one-time `swi1.` code whose token the node
keeps only as a hash; `sw-mcp invite redeem` spends it as a join request; the owner's
`sw-mcp join accept` admits them. Only the owner and admitted members may add Tasks under a
project. See [Getting started](#getting-started).

A session that idles until work arrives:

```sh
claude mcp add --scope user synchronized-work -- sw-mcp serve --channel
# Push (Claude Code channels, research preview):
MCP_PROTOCOL_NEGOTIATION=legacy claude --dangerously-load-development-channels server:synchronized-work
# Anywhere else, the agent runs this under Monitor, one line per event (`--agent` adds the
# overlap warnings meant for one agent, `--as` the notes for its name; the answer to
# work_announce holds the whole command):
sw-mcp pad follow --agent <agent_id> --as <name> --after 0
```

## Operating the node

From 0.3.0 the node stores more kinds of record (work boards, signed-out keys, member lists). An older
node refuses a store it does not fully understand, so do not roll the Worker back past 0.3.0. 0.2.0
clients keep working against the newer node, but signed member lists are checked by 0.3.0 and
later: update them. `SW_PAD_BYTES_PER_PERSON` and `SW_PAD_BYTES_TOTAL` limit what one person and everybody may
keep stored in scratchpads, `SW_PAD_RATE_PER_MIN` how many notes, and as many answers, one person
sends a minute (more than 10 notes are dropped by each `sw-mcp` that receives them),
`SW_PAD_PENDING_MAX` and `SW_PAD_PENDING_PER_WRITER` how many wait for one person in a project, and `SW_TASKS_PER_PERSON` how many projects and Tasks one person has.

From 0.5.0 a device may do what it signed in for. One signed in for `synchronized.work`, the app,
may read and write notes and read boards and trees, and nothing else. **Update the node before any
`sw-mcp`, and every `sw-mcp` before the first sign-in of the app.** `sw-mcp` 0.4.0 to 0.6.0 work with
each other and with either node, except that an older node takes no copy of an answer for the app.

**From 0.7.0 the node and `sw-mcp` speak Citadel protocol 0.12.20, and neither talks to 0.6.0 or
earlier.** The 0.7.0 node reads everything an earlier one stored. After it is deployed, every machine
is offline until the install line at the top is run on it again; it keeps its sign-in, keys and
notes. An older `sw-mcp` writes the refusal to `log/sw-mcp.log` only ("The other node speaks protocol
0.12.4 ..."); from 0.7.0 `whoami`, `device_list`, `work_list` and `sw-mcp setup` say which end has to
be updated. A 0.7.0 `sw-mcp` installed before the node keeps trying until the node is there.

## Releases

`sw-mcp` is released by `.github/workflows/release.yml`, from `main` only: when a push to
`main` carries a workspace version with no `sw-mcp-v<version>` tag yet, the workflow builds
macOS and Linux (arm64 and x64) and Windows x64 (MSVC; OpenSSL vendored), checks each binary's
`--version`, that it links no host OpenSSL and that it names no build-machine home directory
(`xtask home-paths`; every leg builds with `--remap-path-prefix`), signs every archive with
ML-DSA-65, attests it, verifies all of that, and publishes the release, tagging the commit it
built. Nobody tags by hand; bump the version in a PR to release.
Pull requests that touch the release run it as a dry run with a throwaway key.

Until `release/sw-mcp-release.pub` holds a real key, nothing is published. To enable it:

```sh
cargo run -p sw-release-sign -- keygen --private-key /secure/offline/sw-mcp-release.key \
  --public-key release/sw-mcp-release.pub
# store the private key file's contents as the repository secret SW_MCP_RELEASE_MLDSA_KEY,
# then merge the public key: that merge publishes sw-mcp-v<workspace version>.
```

To check a download yourself:

```sh
sha256sum -c sw-mcp-linux-x64.tar.gz.sha256
gh attestation verify sw-mcp-linux-x64.tar.gz --repo Avarok-Cybersecurity/synchronized.work
cargo run -p sw-release-sign -- verify --public-key release/sw-mcp-release.pub \
  --tag sw-mcp-v0.3.0 sw-mcp-linux-x64.tar.gz
```

On Windows: `Get-FileHash -Algorithm SHA256 sw-mcp-windows-x64.zip` must match the first
field of `sw-mcp-windows-x64.zip.sha256`.

## Links

- Avarok Cybersecurity: https://avarok.net
- Author: https://github.com/tbraun96/tbraun96

## Licence

Dual-licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
