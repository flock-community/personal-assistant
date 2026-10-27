// Streams the reply into the conversation page while the model writes it. The stored reply is the one the page
// shows after a reload; the stream is a view only.
const reply = document.getElementById("reply");
if (reply) {
  const rendered = Number(reply.dataset.messages);
  const asked = Number(reply.dataset.approvals);
  const text = reply.querySelector(".text");
  const stats = reply.querySelector(".stats");
  let soFar = "";
  const show = (event) => {
    const data = JSON.parse(event.data);
    reply.hidden = false;
    text.textContent = soFar;
    const s = data.stats;
    stats.textContent = `${s.completionTokens} tokens · ${s.tokensPerSecond.toFixed(1)} tok/s · context ${s.promptTokens}/${s.window}`;
  };
  const source = new EventSource(reply.dataset.events);
  source.addEventListener("state", (event) => {
    // A request for an Approval made before this stream opened changes no Message, so it is counted too.
    const state = JSON.parse(event.data);
    if (state.messages !== rendered || state.approvals !== asked) location.reload();
  });
  source.addEventListener("snapshot", (event) => {
    soFar = JSON.parse(event.data).text;
    show(event);
  });
  source.addEventListener("delta", (event) => {
    soFar += JSON.parse(event.data).text;
    show(event);
  });
  source.addEventListener("done", () => {
    source.close();
    location.reload();
  });
  // The turn ended in a request for an Approval: the page shows it once reloaded.
  source.addEventListener("approval_needed", () => {
    source.close();
    location.reload();
  });
  source.addEventListener("failed", () => {
    reply.hidden = false;
    reply.classList.add("failed");
    text.textContent = "The reply failed before it was stored.";
    stats.textContent = "";
  });
}

const composer = document.querySelector(".composer textarea");
if (composer) {
  composer.addEventListener("keydown", (event) => {
    if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) composer.form.requestSubmit();
  });
}
