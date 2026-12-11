// Close only the requested session tab. No terminal keystrokes are sent.
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { randomUUID } from "node:crypto";

export default {
  id: "airband-session-control",
  setup(ctx) {
    const dir = path.join(os.homedir(), ".airband", "session-tabs");
    fs.mkdirSync(dir, { recursive: true, mode: 0o700 });
    const base = path.join(dir, randomUUID());
    const write = (dest, value) => {
      fs.writeFileSync(base + ".tmp", JSON.stringify(value), { mode: 0o600 });
      fs.renameSync(base + ".tmp", dest);
    };
    const tabs = () => ctx.ui.tabs.enabled() ? ctx.ui.tabs.list() : [];
    const current = () => ctx.ui.router.current()?.sessionID;
    const open = () => [...new Set([...tabs().map(tab => tab.sessionID), current()].filter(Boolean))];
    // Each in-flight handoff has its own receipt, even when two tabs share a terminal.
    const closed = new Map();
    let seen = "", at = 0, pending;
    function update() {
      try {
        const sessions = open();
        const now = Date.now(), key = JSON.stringify(sessions);
        if (key !== seen || now - at >= 4000) {
          write(base + ".json", { sessions, at: now });
          for (const [receipt, tab] of closed) {
            if (now - tab.at > 600000) closed.delete(receipt);
          }
          seen = key;
          at = now;
        }
        if (pending) {
          const ok = sessions.includes(pending.session) === (pending.action === "restore");
          if (!ok && now < pending.expires) return;
          write(base + ".reply", { nonce: pending.nonce, ok, reason: ok ? "" : "The terminal did not confirm the tab change." });
          if (ok && pending.action === "restore") closed.delete(pending.receipt);
          pending = undefined;
        }
        if (!fs.existsSync(base + ".request")) return;
        const q = JSON.parse(fs.readFileSync(base + ".request", "utf8"));
        fs.unlinkSync(base + ".request");
        if (!Number.isFinite(q.expires) || now > q.expires || typeof q.session !== "string") return;
        const id = q.session;
        const previous = closed.get(q.receipt);
        let reason = "This conversation is no longer open in the terminal.";
        if (q.action === "close" && sessions.includes(id) && !tabs().some(tab => tab.sessionID === id && tab.busy)) {
          const active = current() === id;
          if (ctx.ui.tabs.enabled()) ctx.ui.tabs.close(id);
          if (current() === id) ctx.ui.router.navigate({ type: "home" });
          closed.set(q.nonce, { id, active, at: now });
          pending = q;
        } else if (q.action === "restore" && previous?.id === id) {
          if (previous.active && !current()) ctx.ui.router.navigate({ type: "session", sessionID: id });
          else if (ctx.ui.tabs.enabled()) ctx.ui.tabs.open(id);
          pending = q;
        }
        if (!pending) {
          if (tabs().some(tab => tab.sessionID === id && tab.busy)) reason = "The terminal still shows this session working.";
          write(base + ".reply", { nonce: q.nonce, ok: false, reason });
        }
        seen = "";
      } catch { /* A closing tab or an unavailable control folder can be checked again. */ }
    }
    update();
    const timer = setInterval(update, 350);
    timer.unref?.();
    return () => {
      clearInterval(timer);
      for (const ext of [".json", ".request", ".reply", ".tmp"]) {
        try { fs.unlinkSync(base + ext); } catch {}
      }
    };
  }
};
