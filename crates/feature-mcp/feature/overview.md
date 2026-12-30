An MCP server gives the assistant tools for something it does not know itself, such as Home Assistant or a service at work. You add a server by its web address, and choose for each of its tools whether the assistant may use it.

**Every tool asks first.** A call shows what it sends, and you allow it once or for this Session. After the assistant read something from a server, a mail or a search, the next call to a server asks again, also when you allowed the tool for this Session. Changing a server or its tools ends what you allowed for the Session. Each call is recorded as a Disclosure.

**What you choose for a tool:**

- **Can change something**: the choice every new tool starts with. When such a call fails, the assistant is told that it may have been made.
- **Only reads**: the tool looks something up and changes nothing. A server can say this about its tools, and the page then shows it, but nobody checks it.
- **Off**: the assistant does not see the tool.

**The tools are kept as they were when you added the server.** A server cannot change them unseen. "Read the tools again" takes over new and changed ones, and a changed tool goes back to "Can change something".

With more than 8 tools on, or tools with long descriptions, each turn offers the ones that fit your last messages best, at most 8.

**Not supported:** servers that run as a program on this computer (stdio), servers that need a sign-in in the browser (OAuth), and the older transport with an address that ends in `/sse`.
