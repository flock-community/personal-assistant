// Stands in for oMLX or llama-server so the real-stack e2e runs without a model. Echoes the
// last user message, which shows the text crossed client, server and the
// model port. Answers an Extraction with JSON that names the Session.
import { createServer } from "node:http";

createServer((req, res) => {
  let body = "";
  req.on("data", (chunk) => (body += chunk));
  req.on("end", () => {
    const request = JSON.parse(body || "{}");
    // The backend puts the current time above the user's latest Message; the echo leaves it out.
    const heard = request.messages?.at(-1)?.content?.replace(/^Current time: .*\n/, "");
    // An Extraction asks for JSON: it states nothing, and names the Session after its first message.
    const content = request.response_format
      ? JSON.stringify({
          thread: "",
          intent: "",
          statements: [],
          supersedes: [],
          corrects: [],
          title: `Titled: ${heard.split("Messages:\n[0] ")[1]?.split("\n")[0]}`,
        })
      : `heard: ${heard}`;
    res.setHeader("Content-Type", "application/json");
    res.end(JSON.stringify({ choices: [{ message: { role: "assistant", content } }] }));
  });
}).listen(18000, "127.0.0.1");
