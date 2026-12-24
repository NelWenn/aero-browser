(function () {
  "use strict";
  var seq = 0;
  function nextId() {
    seq += 1;
    return "shell-" + seq;
  }
  function query(envelope) {
    return new Promise(function (resolve) {
      var text;
      try {
        text = typeof envelope === "string" ? envelope : JSON.stringify(envelope);
      } catch (e) {
        resolve({ ok: false, error: "serialize: " + e });
        return;
      }
      if (typeof window.cefQuery !== "function") {
        resolve({ ok: false, error: "cefQuery indisponible" });
        return;
      }
      var settled = false;
      window.cefQuery({
        request: text,
        persistent: false,
        onSuccess: function (response) {
          if (settled) return;
          settled = true;
          try {
            resolve(JSON.parse(response));
          } catch (e) {
            resolve({ ok: false, error: "réponse non JSON" });
          }
        },
        onFailure: function (code, message) {
          if (settled) return;
          settled = true;
          resolve({ ok: false, error: message, code: code });
        }
      });
    });
  }
  function call(type, payload) {
    return query({
      v: 1,
      id: nextId(),
      token: window.__AERO_TOKEN || "",
      type: type,
      payload: payload || {}
    });
  }
  function show(id, value) {
    var el = document.getElementById(id);
    if (el) el.textContent = typeof value === "string" ? value : JSON.stringify(value, null, 2);
  }

  async function boot() {
    var statusEl = document.getElementById("status");
    if (!window.__AERO_TOKEN) {
      statusEl.innerHTML = '<span class="pill fail">jeton absent</span>';
      show("state", "session.js n'a pas fourni de jeton.");
      console.log("AERO_SHELL_READY token=missing");
      return;
    }
    var ready = await call("ui.ready", {});
    if (!ready.ok) {
      statusEl.innerHTML = '<span class="pill fail">ui.ready refusé</span>';
      show("state", ready);
      console.log("AERO_SHELL_READY token=present ui_ready=failed");
      return;
    }
    statusEl.innerHTML = '<span class="pill ok">session enregistrée</span><span class="pill">frame principale</span>';
    show("state", ready);
    var theme = await call("theme.get", {});
    show("output", theme);
    console.log("AERO_SHELL_READY token=present ui_ready=ok theme_ok=" + (theme.ok ? "1" : "0"));

    document.getElementById("btn-theme").addEventListener("click", async function () {
      show("output", await call("theme.get", {}));
    });
    document.getElementById("btn-settings").addEventListener("click", async function () {
      show("output", await call("settings.get", {}));
    });
    document.getElementById("btn-open").addEventListener("click", async function () {
      show("output", await call("navigation.open", { url: "https://example.invalid/aero-demo", disposition: "current" }));
    });
  }
  window.addEventListener("DOMContentLoaded", boot);
})();
