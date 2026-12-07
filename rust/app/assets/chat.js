const form = document.querySelector("#chat");

function htmlProblem(html) {
  const page = new DOMParser().parseFromString(html, "text/html");
  return {
    message: page.querySelector(".problem-message")?.textContent,
    details: page.querySelector(".problem-details")?.textContent,
  };
}

function showProblem(target, problem) {
  const message = document.createElement("p");
  message.textContent = problem.message || "Lanolin could not complete the request. Reload and try again.";
  target.replaceChildren(message);
  if (problem.details) {
    const details = document.createElement("details");
    const summary = document.createElement("summary");
    summary.textContent = "Details";
    const text = document.createElement("p");
    text.textContent = problem.details;
    details.append(summary, text);
    target.append(details);
  }
}

document.body.addEventListener("htmx:responseError", (event) => {
  const target = event.detail.target;
  const message = document.querySelector("#message");
  const problem = htmlProblem(event.detail.xhr.responseText);
  if (target?.id === "actions") {
    if (message) showProblem(message, problem);
  } else if (target) {
    showProblem(target, problem);
  }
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
    const failure = document.createElement("div");
    failure.setAttribute("role", "status");
    const sources = document.createElement("ul");
    sources.className = "sources";
    sources.setAttribute("aria-label", "File citations");
    turn.append(title, answer, sources, failure);
    turns.append(turn);
    status.textContent = "Thinking…";

    try {
      const response = await fetch(form.action, {
        method: "POST",
        body: new URLSearchParams({ question: prompt }),
        signal: controller.signal,
      });
      if (!response.ok) {
        showProblem(failure, htmlProblem(await response.text()));
        status.textContent = "Question could not be answered.";
        return;
      }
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
            showProblem(failure, JSON.parse(data));
            status.textContent = "Question could not be answered.";
            return;
          } else if (kind === "done") {
            finished = true;
          }
        }
      }
      status.textContent = finished ? "Answer ready." : "The answer stream closed early. Try asking again.";
    } catch (error) {
      if (error.name === "AbortError") {
        status.textContent = "Answer stopped.";
      } else {
        status.textContent = "Question could not be answered.";
        showProblem(failure, {
          message: "The answer connection was interrupted. Try asking again.",
          details: error.name,
        });
      }
    } finally {
      controller = undefined;
      syncInput();
    }
  });
}
