const form = document.querySelector("#chat");

document.body.addEventListener("htmx:responseError", (event) => {
  const message = document.querySelector("#message");
  if (message) message.textContent = event.detail.xhr.responseText || "The request failed.";
});

if (form) form.addEventListener("submit", async (event) => {
  event.preventDefault();
  const answer = document.querySelector("#answer");
  const sources = document.querySelector("#sources");
  const status = document.querySelector("#chat-status");
  const button = form.querySelector("button");
  button.disabled = true;
  answer.textContent = "";
  sources.replaceChildren();
  status.textContent = "Waiting for an answer…";

  try {
    const response = await fetch(form.action, {
      method: "POST",
      body: new URLSearchParams(new FormData(form)),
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
            item.textContent = `${source.path}:${source.line_start}–${source.line_end}`;
            sources.append(item);
          }
        } else if (kind === "text") {
          status.textContent = "";
          answer.append(document.createTextNode(JSON.parse(data)));
        } else if (kind === "failure") {
          throw new Error(JSON.parse(data));
        } else if (kind === "done") {
          finished = true;
        }
      }
    }
    status.textContent = finished ? "" : "The answer stream closed early.";
  } catch (error) {
    status.textContent = error.message || "The answer stream failed.";
  } finally {
    button.disabled = false;
  }
});
