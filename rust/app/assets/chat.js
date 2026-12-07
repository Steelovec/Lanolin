const form = document.querySelector("#chat");

document.body.addEventListener("htmx:responseError", (event) => {
  const message = document.querySelector("#message");
  if (message) message.textContent = event.detail.xhr.responseText || "The request failed.";
});

if (form) {
  const input = document.querySelector("#chat-input");
  const question = document.querySelector("#question");
  const stop = document.querySelector("#stop");
  const status = document.querySelector("#chat-status");
  const turns = document.querySelector("#turns");
  let controller;

  const syncInput = () => {
    input.disabled = Boolean(controller) || document.querySelector("#preparation")?.dataset.ready !== "true";
    stop.hidden = !controller;
  };
  document.body.addEventListener("htmx:afterSwap", (event) => {
    if (event.detail.target.id === "actions") syncInput();
  });
  form.querySelectorAll(".chip").forEach((chip) => {
    chip.addEventListener("click", () => {
      question.value = chip.textContent.trim();
      question.focus();
    });
  });
  stop.addEventListener("click", () => controller?.abort());
  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    if (input.disabled) return;
    const prompt = question.value.trim();
    if (!prompt) return;
    controller = new AbortController();
    syncInput();

    const turn = document.createElement("article");
    turn.className = "turn";
    const title = document.createElement("h3");
    title.textContent = prompt;
    const answer = document.createElement("div");
    answer.className = "answer";
    const sources = document.createElement("ul");
    sources.className = "sources";
    sources.setAttribute("aria-label", "File citations");
    turn.append(title, answer, sources);
    turns.append(turn);
    status.textContent = "Thinking…";

    try {
      const response = await fetch(form.action, {
        method: "POST",
        body: new URLSearchParams({ question: prompt }),
        signal: controller.signal,
      });
      if (!response.ok) throw new Error(await response.text());
      if (!response.body) throw new Error("The browser could not open the answer stream.");

      const reader = response.body.pipeThrough(new TextDecoderStream()).getReader();
      let pending = "";
      let finished = false;
      while (true) {
        const { value, done } = await reader.read();
        if (done) break;
        pending += value;
        let boundary;
        while ((boundary = pending.indexOf("\n\n")) !== -1) {
          const frame = pending.slice(0, boundary);
          pending = pending.slice(boundary + 2);
          const kind = frame.split("\n").find((line) => line.startsWith("event: "))?.slice(7);
          const data = frame.split("\n").find((line) => line.startsWith("data: "))?.slice(6);
          if (!data) continue;
          if (kind === "sources") {
            for (const source of JSON.parse(data)) {
              const item = document.createElement("li");
              const link = document.createElement("a");
              link.href = source.url;
              link.textContent = `${source.path}:${source.line_start}`;
              item.append(link);
              sources.append(item);
            }
          } else if (kind === "text") {
            status.textContent = "Writing answer…";
            answer.append(document.createTextNode(JSON.parse(data)));
          } else if (kind === "failure") {
            throw new Error(JSON.parse(data));
          } else if (kind === "done") {
            finished = true;
          }
        }
      }
      status.textContent = finished ? "Answer ready." : "The answer stream closed early. Try asking again.";
    } catch (error) {
      status.textContent = error.name === "AbortError" ? "Answer stopped." : error.message;
    } finally {
      controller = undefined;
      syncInput();
    }
  });
}
