// The first path segment of every endpoint in contract/session.ws. The dev server and `vite preview` proxy these to
// the backend; api-prefixes.test.ts fails when the contract gains one that is missing here.
export const apiPrefixes = [
  "/approvals",
  "/assistant",
  "/audit",
  "/blocked-calls",
  "/calendar",
  "/disclosures",
  "/facts",
  "/harness",
  "/mail",
  "/messages",
  "/models",
  "/notebook",
  "/projects",
  "/personal-data",
  "/relations",
  "/rounds",
  "/sessions",
  "/tasks",
  "/vault",
  "/voice-notes",
] as const;
