// Stands in for oMLX or llama-server so the real-stack e2e runs without a model. Echoes the
// last user message, which shows the text crossed client, server and the
// model port. Answers an Extraction with JSON that names the Session. When the request offers tools and the last user
// Message mentions mail, it asks for gmail_search_messages; once a tool result is the last message, it quotes the result.
// A request to label mail as Paid asks for gmail_search_messages, then gmail_modify_labels on the mail it found.
import { createServer } from "node:http";

const lastUserText = (request) => request.messages.findLast((m) => m.role === "user")?.content ?? "";

createServer((req, res) => {
  let body = "";
  req.on("data", (chunk) => (body += chunk));
  req.on("end", () => {
    const request = JSON.parse(body || "{}");
    const last = request.messages?.at(-1);
    // The backend puts the current time above the user's latest Message; the echo leaves it out.
    const heard = request.messages?.at(-1)?.content?.replace(/^Current time: .*\n/, "");
    // An Extraction asks for JSON: it states nothing, and names the Session after its first message.
    const sendToolCall = (name = "gmail_search_messages", args = '{"query":"invoice"}') => {
      const send = (data) => res.write(`data: ${JSON.stringify(data)}\n\n`);
      res.setHeader("Content-Type", "text/event-stream");
      send({
        choices: [
          {
            index: 0,
            delta: {
              role: "assistant",
              tool_calls: [{ index: 0, id: "call_1", type: "function", function: { name, arguments: args } }],
            },
          },
        ],
      });
      send({ choices: [{ index: 0, delta: {}, finish_reason: "tool_calls" }] });
      send({ choices: [], usage: { prompt_tokens: 1200, completion_tokens: 20 } });
      res.end("data: [DONE]\n\n");
    };
    const labelling = request.stream && request.tools?.length && /label .*as Paid/i.test(lastUserText(request));
    if (labelling && last?.role === "user") return sendToolCall();
    if (labelling && last?.role === "tool" && last.content.startsWith("Result of gmail search_messages")) {
      return sendToolCall("gmail_modify_labels", '{"message_id":"m-invoice","add":["Paid"]}');
    }
    if (request.stream && request.tools?.length && last?.role === "user" && /mail/i.test(last.content)) return sendToolCall();
    const quoted = last?.role === "tool" ? last.content.match(/INV-\d+/)?.[0] : undefined;
    const content = labelling && last?.role === "tool"
      ? "The invoice mail is labelled Paid."
      : quoted
      ? `The mail is about invoice ${quoted}.`
      : request.response_format
      ? JSON.stringify({
          thread: "",
          intent: "",
          statements: [],
          supersedes: [],
          corrects: [],
          title: `Titled: ${heard.split("Messages:\n[0] ")[1]?.split("\n")[0]}`,
        })
      : `heard: ${heard}`;
    if (!request.stream) {
      res.setHeader("Content-Type", "application/json");
      res.end(JSON.stringify({ choices: [{ message: { role: "assistant", content } }] }));
      return;
    }
    // A streamed reply, word by word as llama-server and oMLX send it, so the client shows it before it is stored.
    res.setHeader("Content-Type", "text/event-stream");
    const pieces = content.split(/(?= )/);
    const send = (data) => res.write(`data: ${JSON.stringify(data)}\n\n`);
    let i = 0;
    const next = () => {
      if (i < pieces.length) {
        send({ choices: [{ index: 0, delta: { content: pieces[i++] } }] });
        setTimeout(next, 150);
        return;
      }
      send({ choices: [], usage: { prompt_tokens: 1200, completion_tokens: pieces.length } });
      res.end("data: [DONE]\n\n");
    };
    next();
  });
}).listen(Number(process.env.STUB_PORT ?? 18000), "127.0.0.1");
