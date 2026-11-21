const ticket = location.hash.slice(1);
history.replaceState(null, "", location.pathname);

function openApp() {
  if (window === parent) {
    location.replace("/");
    return;
  }
  function navigate({ origin, source, data }) {
    if (origin !== parentOrigin || source !== parent || data?.type !== "soda-preview-navigate") return;
    if (Object.keys(data).length !== 2 || typeof data.navigation_id !== "string"
        || !/^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/.test(data.navigation_id)
        || data.navigation_id === "00000000-0000-0000-0000-000000000000") return;
    removeEventListener("message", navigate);
    history.replaceState(null, "", location.pathname + "?navigation=" + data.navigation_id);
    location.replace("/");
  }
  addEventListener("message", navigate);
  parent.postMessage({ type: "soda-preview-authorized" }, parentOrigin);
}

async function ready() {
  if (!alreadyAuthorized) {
    const response = await fetch("./authorize", {
      method: "POST",
      headers: { "Content-Type": "text/plain" },
      body: ticket,
    });
    if (response.status !== 204) throw Error("authorization");
  }
  if (document.readyState !== "complete") {
    await new Promise(resolve => addEventListener("load", resolve, { once: true }));
  }
  openApp();
}

ready().catch(() => {
  document.getElementById("state").textContent = "Preview authorization failed. Start a new preview session.";
});
