# The user hands work to a coding agent under a Brief they approve

Amends ADR 0020, ADR 0031 and ADR 0041.

## Context

- The user wants the assistant to hand work to coding agents that are on the same computer: Pi and Claude Code.
- An agent of this kind reads files, runs commands and uses the network. It uses a model of its own. Claude Code uses a
  model of Anthropic. Pi uses the model that the user set up in Pi, which can be a local one.
- The assistant cannot see what an agent sends, and cannot limit where it connects (ADR 0031).
- The glossary named Delegated Capability, and left open what may cross.
- Pi has no permission system. Claude Code has a mode in which it judges each command itself.

## Decision

The user hands work to an agent as a **Delegation**: a **Brief**, one agent and one folder. The Brief is the only thing
that the assistant sends. The user reads the full Brief and approves it each time.

- **Approval.** The Connector `agents` has one tool, `hand_over`, an Outward Act. It offers Once only. The model can ask
  for it in a Session. The user can also write a Brief, or start a draft, in the Agents view. Both go through the
  outbound port, which writes the Disclosure first.
- **Drafts.** Another part of the assistant can propose a Delegation. It is stored as a draft, and nothing is sent before
  the user starts it. The model cannot start a draft.
- **Folder.** The user lists the folders on the Features page. Each one is the top folder of a git repository.
- **Work.** The agent works in a git worktree, on a branch `assistant/<id>` made from the last commit. When it ends, the
  assistant commits what is left and removes the worktree. The branch stays when it has changes. What the agent left is
  never committed to a branch of the user, and a branch that holds commits of the agent is never moved back or removed.
  Nothing is merged.
- **Result.** The answer of the agent is a Message in the Session the work was asked in. It counts as Connector content,
  so the next calls ask for an Approval again. No Extraction reads it.
- **Progress.** The assistant keeps each step that the agent reports: what it says, and each tool it uses with the file or
  the command. The Agents view shows them while the agent works and afterwards, and the Audit has them. They are plain
  text without terminal codes. The model does not get them.
- **Session.** The agent keeps its own session, under the id of the Delegation. When the work has ended, the Agents view
  gives the command that opens it in a terminal. The user cannot send a message to an agent while it works.
- **Limits.** One agent works at a time, for one hour at most. The user can stop it. Then the agent has five seconds to
  end its own commands, and after that all of them are killed. An agent that works on after the backend was killed is
  stopped at the next start. Work that waits starts only when the agents and the folder are still allowed at that
  moment. Work that was under way when the backend stopped is Interrupted, and is not started again.
- **Environment.** The agent gets a short list of environment variables. It does not get the secrets of the Connectors or
  the SSH agent. Git refuses a push in this environment.

## Why

- The Brief holds what the model knows of the user. When the user reads it each time, they decide what crosses.
- The outbound port already has the Approval, the Disclosure and the Blocked Call.
- A branch lets the user read the work before they use it, and keeps their own files as they are.
- The answer is text that the user did not write. It can hold instructions from a web page or a file that the agent read.

## Considered options

- **Approve an agent for a folder from then on.** Rejected. The user would not read later Briefs.
- **Pi with a local model only.** Rejected by the user. They accept that an agent on a cloud model sends files of the
  folder to its provider.
- **A sandbox for the agent.** Rejected for now. It needs a different implementation for each operating system, and the
  agent needs the network and its own sign-in.
- **Work in the folder of the user.** Rejected. The changes of the agent and of the user would mix.
- **Claude Code without permission checks.** Rejected. Its auto mode refuses dangerous commands, and it runs without
  questions.
- **Messages to an agent while it works.** Rejected for now. Each message is a text that leaves, so each one needs an
  Approval and a Disclosure. The agent must then also run in a mode that keeps its input open.
- **Cloud agents.** Rejected for now. They need an account and a repository at a service.

## Consequences

- The agent runs with the rights of the user. It can read files outside the folder and send them to a provider. The
  Features page, the Approval and the Agents view say so.
- The refusal of a push and the short list of variables are guards against mistakes. An agent can go around them.
- The Disclosure says what the assistant sent. It does not say what the agent sent.
- `crates/feature-agents` starts programs and is on the list in the egress test.
- Erase Everything stops the agent and deletes each Delegation. The branches, what a provider kept, and the
  session in the storage of the agent (`~/.claude`, `~/.pi`) stay.
- The steps are what the agent reports. They are not proof of everything that it did.
- Files that are not committed or that git ignores are not in the worktree. An agent can need to install packages first.
- We open this decision again when a sandbox is available, or when the user wants an agent that is not on this computer.
