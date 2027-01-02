The assistant can hand a piece of work to a coding agent on this computer: **Pi** or **Claude Code**. Ask for it in a conversation, or write the work yourself in the Agents view.

**You approve the exact text first.** The agent gets a brief, which says what to do. It knows nothing else of your conversations, notes or mail. You read the whole brief before it is sent, every time, and each one is recorded as a Disclosure.

**It works in a folder you listed.** The folder must be a git repository. The agent works in a copy of it on a git branch of its own, from your last commit, so your own files stay as they are. Changes you have not committed, and files git ignores, are not in the copy. When it is done, you find its answer in the conversation and its changes on the branch. Nothing is merged or pushed for you.

**What the agent can reach.** An agent runs with your rights on this computer. It can read files outside the folder, use the network, and send what it reads to the provider of its model. Claude Code uses Anthropic's models. Pi uses the model you set up in Pi, which can be one on this computer. The assistant shows what the agent reports, but cannot check or limit what it does. Hand it work only in folders you trust.

**You can follow along.** The Agents view shows what the agent says, and which files and commands it uses, while it works and afterwards. When it is done, you also find a command there that opens its session in Pi or Claude Code, so you can go on with it yourself. The agent keeps that session in its own storage, and erasing the data of the assistant does not remove it.

With the **chief of staff** on, what an agent finished or could not do also comes on your list of decisions.

One agent works at a time, for at most an hour. You can stop it at any moment, and what it changed stays on its branch.

**What you need:** `pi` or `claude` installed on this computer and signed in, and one folder.
