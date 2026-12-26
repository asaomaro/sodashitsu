import { PreviewHelperProof, PreviewLocalOrigin, PreviewId, type PreviewHelperProbe } from "@sodashitsu/protocol";

async function isLoopbackPermissionDenied(): Promise<boolean> {
  try {
    const perms = navigator.permissions;
    if (!perms?.query) return false;
    const status = await perms.query({ name: "loopback-network" as PermissionName });
    return status.state === "denied";
  } catch {
    return false;
  }
}

/** An API locator is not proof. Tries Chrome LNA CORS JSON fetch first, falling back to loopback iframe. */
export async function readLocalHelperProof(probe: PreviewHelperProbe, signal: AbortSignal): Promise<{id:string;secret:string}> {
  PreviewId.parse(probe.id);
  PreviewLocalOrigin.parse(probe.origin);
  if (probe.url !== `${probe.origin}/probe`) throw new Error("invalid helper probe");
  if (await isLoopbackPermissionDenied()) {
    throw new Error("ブラウザのローカルネットワークアクセス権限が拒否されています。サイト設定で許可してください。");
  }

  // 1. Try Chrome LNA-compliant CORS JSON probe with retry (handles WSL localhost forwarding warm-up).
  const fetchDeadline = Date.now() + 5_000;
  while (!signal.aborted && Date.now() < fetchDeadline) {
    try {
      const init: RequestInit & { targetAddressSpace?: string } = {
        method: "GET",
        mode: "cors",
        credentials: "omit",
        redirect: "error",
        cache: "no-store",
        headers: { Accept: "application/json" },
        signal,
        targetAddressSpace: "loopback",
      };
      const res = await fetch(probe.url, init);
      if (res.ok) {
        const data = await res.json();
        if (data?.type === "soda-preview-helper-probe") {
          const parsed = PreviewHelperProof.safeParse({ id: data.id, secret: data.secret });
          if (parsed.success && parsed.data.id === probe.id) return parsed.data;
        }
      }
      break;
    } catch {
      if (signal.aborted) throw new Error("helper probe cancelled");
      if (await isLoopbackPermissionDenied()) {
        throw new Error("ブラウザのローカルネットワークアクセス権限が拒否されています。サイト設定で許可してください。");
      }
      await new Promise<void>((resolve) => {
        const onAbort = () => {
          clearTimeout(t);
          resolve();
        };
        const t = setTimeout(() => {
          signal.removeEventListener("abort", onAbort);
          resolve();
        }, 400);
        signal.addEventListener("abort", onAbort, { once: true });
      });
    }
  }

  // 2. Fallback to hidden loopback iframe postMessage.
  return new Promise((resolve, reject) => {
    const frame = document.createElement("iframe");
    frame.hidden = true;
    frame.allow = `local-network-access ${probe.origin}; local-network ${probe.origin}; loopback-network ${probe.origin}`;
    frame.setAttribute("data-preview-helper-probe", "");
    frame.sandbox.add("allow-scripts", "allow-same-origin");
    const finish = (error?: Error, proof?: {id:string;secret:string}) => {
      clearTimeout(timer); window.removeEventListener("message", message); signal.removeEventListener("abort", abort); frame.remove();
      if (proof) resolve(proof); else reject(error ?? new Error("helper probe failed"));
    };
    const message = (event: MessageEvent) => {
      if (event.source !== frame.contentWindow || event.origin !== probe.origin || event.data?.type !== "soda-preview-helper-probe") return;
      const proof = PreviewHelperProof.safeParse({id:event.data.id,secret:event.data.secret});
      if (proof.success && proof.data.id === probe.id) finish(undefined, proof.data);
    };
    const abort = () => finish(new Error("helper probe cancelled"));
    const timer = setTimeout(() => finish(new Error("helper probe timed out")), 25_000);
    window.addEventListener("message", message);
    signal.addEventListener("abort", abort, {once:true});
    if (signal.aborted) { abort(); return; }
    frame.src = probe.url;
    document.body.append(frame);
  });
}
