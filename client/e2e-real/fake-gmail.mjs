// Stands in for Google's token endpoint and the Gmail API, so the real-stack e2e runs the Gmail Connector without
// Google. One invented mail; nothing here is real data. It records label changes so the spec can count them.
import { createServer } from "node:http";

const b64 = (text) => Buffer.from(text).toString("base64url");
const MAIL = {
  id: "m-invoice",
  snippet: "the invented invoice INV-0001 is due on Friday",
  headers: {
    From: "Fake Sender <fake.sender@example.invalid>",
    To: "test.person@example.invalid",
    Subject: "Invoice INV-0001",
    Date: "Mon, 5 Oct 2026 09:00:00 +0000",
  },
  body: "the invented invoice INV-0001 is due on Friday",
};

const LABELS = [
  { id: "INBOX", name: "INBOX", type: "system" },
  { id: "UNREAD", name: "UNREAD", type: "system" },
  { id: "Label_1", name: "Paid", type: "user" },
];
// What the Connector asked to change, for the spec to read at /__test/modifications.
const modifications = [];

createServer((req, res) => {
  let body = "";
  req.on("data", (chunk) => (body += chunk));
  req.on("end", () => {
    const url = new URL(req.url, "http://127.0.0.1:18081");
    const json = (status, body) => {
      res.writeHead(status, { "Content-Type": "application/json" });
      res.end(JSON.stringify(body));
    };
    if (url.pathname === "/__test/modifications") return json(200, modifications);
    if (url.pathname === "/gmail/v1/users/me/labels") return json(200, { labels: LABELS });
    if (req.method === "POST" && url.pathname === `/gmail/v1/users/me/messages/${MAIL.id}/modify`) {
      modifications.push(JSON.parse(body));
      return json(200, { id: MAIL.id, threadId: "t-1", labelIds: ["INBOX", "Label_1"] });
    }
    if (url.pathname === "/token") return json(200, { access_token: "fake-access-token", expires_in: 3600, token_type: "Bearer" });
    if (url.pathname === "/gmail/v1/users/me/messages") return json(200, { messages: [{ id: MAIL.id, threadId: "t-1" }] });
    if (url.pathname === `/gmail/v1/users/me/messages/${MAIL.id}`) {
      const headers = Object.entries(MAIL.headers).map(([name, value]) => ({ name, value }));
      return json(200, {
        id: MAIL.id,
        snippet: MAIL.snippet,
        payload: { mimeType: "text/plain", headers, body: { data: b64(MAIL.body) } },
      });
    }
    json(404, {});
  });
}).listen(18081, "127.0.0.1");
