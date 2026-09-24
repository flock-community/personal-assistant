// Stands in for oMLX or llama-server so the real-stack e2e runs without a model. Echoes the
// last user message, which shows the text crossed client, server and the
// model port.
import { createServer } from "node:http";

createServer((req, res) => {
  let body = "";
  req.on("data", (chunk) => (body += chunk));
  req.on("end", () => {
    const heard = JSON.parse(body || "{}").messages?.at(-1)?.content;
    res.setHeader("Content-Type", "application/json");
    res.end(JSON.stringify({ choices: [{ message: { role: "assistant", content: `heard: ${heard}` } }] }));
  });
}).listen(18000, "127.0.0.1");
