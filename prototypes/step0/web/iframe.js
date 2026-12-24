(function () {
  "use strict";
  function send(msg) {
    var data = { aero: msg.kind };
    if (msg.kind === "iframe-query") {
      data.ok = msg.ok;
      data.code = msg.code;
      data.error = msg.error;
    } else if (msg.kind === "iframe-session-js") {
      data.status = msg.status;
    }
    try { parent.postMessage(data, "*"); } catch (e) {}
    var out = document.getElementById("out");
    if (out) out.textContent = JSON.stringify(msg);
  }

  var env = {
    v: 1,
    id: "iframe-1",
    token: (window.__AERO_TOKEN || "") || "0".repeat(64),
    type: "theme.get",
    payload: {}
  };
  if (typeof window.cefQuery !== "function") {
    send({ kind: "iframe-query", ok: false, code: 0, error: "cefQuery indisponible" });
  } else {
    window.cefQuery({
      request: JSON.stringify(env),
      persistent: false,
      onSuccess: function (response) {
        send({ kind: "iframe-query", ok: true, code: 0, error: "accepté: " + String(response).slice(0, 100) });
      },
      onFailure: function (code, message) {
        send({ kind: "iframe-query", ok: false, code: code, error: message });
      }
    });
  }

  // session.js ne doit pas fournir le jeton à une sous-frame.
  fetch("aero://ui/session.js", { cache: "no-store" })
    .then(function (r) { send({ kind: "iframe-session-js", status: r.status }); })
    .catch(function () { send({ kind: "iframe-session-js", status: 0 }); });
})();
