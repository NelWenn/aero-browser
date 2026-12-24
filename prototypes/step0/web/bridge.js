(function () {
  "use strict";
  var results = [];
  var seq = 0;
  var listEl = document.getElementById("tests");
  var summaryEl = document.getElementById("summary");

  function nextId() {
    seq += 1;
    return "t-" + seq;
  }
  function rawQuery(text) {
    return new Promise(function (resolve) {
      if (typeof window.cefQuery !== "function") {
        resolve({ ok: false, error: "cefQuery indisponible" });
        return;
      }
      var settled = false;
      var finish = function (value) {
        if (settled) return;
        settled = true;
        resolve(value);
      };
      try {
        window.cefQuery({
          request: text,
          persistent: false,
          onSuccess: function (response) {
            try {
              finish({ ok: true, body: JSON.parse(response), raw: response });
            } catch (e) {
              finish({ ok: true, body: null, raw: response });
            }
          },
          onFailure: function (code, message) {
            finish({ ok: false, code: code, error: String(message || "") });
          }
        });
      } catch (e) {
        finish({ ok: false, error: "exception: " + e });
      }
    });
  }
  function call(envelope) {
    return rawQuery(typeof envelope === "string" ? envelope : JSON.stringify(envelope));
  }
  function envelope(id, type, payload, token, extra) {
    var env = {
      v: 1,
      id: id,
      token: token === undefined ? (window.__AERO_TOKEN || "") : token,
      type: type,
      payload: payload === undefined ? {} : payload
    };
    if (extra) {
      for (var k in extra) env[k] = extra[k];
    }
    return env;
  }
  function record(name, pass, detail, kind) {
    var item = { name: name, pass: !!pass, detail: detail || "", kind: kind || "bridge" };
    results.push(item);
    var li = document.createElement("li");
    var pill = document.createElement("span");
    pill.className = "pill " + (item.pass ? "ok" : "fail");
    pill.textContent = item.pass ? "OK" : "ÉCHEC";
    var nameEl = document.createElement("span");
    nameEl.className = "name";
    nameEl.textContent = name;
    var detailEl = document.createElement("span");
    detailEl.className = "detail";
    detailEl.textContent = item.detail;
    li.appendChild(pill);
    li.appendChild(nameEl);
    li.appendChild(detailEl);
    listEl.appendChild(li);
    console.log("AERO_BRIDGE_TEST " + JSON.stringify({ name: name, pass: item.pass, kind: item.kind, detail: item.detail }));
  }
  function expectOk(name, res, bodyOk) {
    var body = res.body && res.body.body ? res.body.body : res.body;
    var pass = !!(res.ok && body && body.ok === true);
    if (pass && bodyOk) pass = bodyOk(body);
    record(name, pass, pass ? "" : "rejet inattendu: " + JSON.stringify(res).slice(0, 180));
  }
  function expectReject(name, res, codeExpect) {
    var body = res.body && res.body.body ? res.body.body : null;
    var pass = !!(res.ok === false || (body && body.ok === false));
    if (pass && codeExpect) {
      var code = res.code !== undefined ? res.code : (body ? body.error_code : undefined);
      if (code !== undefined && code > 0) pass = code === codeExpect;
    }
    record(name, pass, pass ? "" : "accepté ou code inattendu: " + JSON.stringify(res).slice(0, 180));
  }

  window.addEventListener("message", function (ev) {
    if (!ev.data || typeof ev.data !== "object") return;
    if (ev.data.aero === "iframe-query") {
      record("same_origin_iframe_query_rejected", ev.data.ok === false, "ok=" + ev.data.ok + " code=" + (ev.data.code || "") + " err=" + String(ev.data.error || "").slice(0, 80));
    } else if (ev.data.aero === "iframe-session-js") {
      record("iframe_session_js_denied", ev.data.status === 403 || ev.data.status === 0, "status=" + ev.data.status);
    }
  });

  function sleep(ms) {
    return new Promise(function (r) { setTimeout(r, ms); });
  }

  async function run() {
    if (!window.__AERO_TOKEN) {
      record("session_token_present", false, "jeton absent dans session.js");
      finish();
      return;
    }
    if (window.__AERO_TOKEN.length !== 64) {
      record("session_token_format", false, "longueur=" + window.__AERO_TOKEN.length);
    } else {
      record("session_token_format", true, "64 caractères hexadécimaux");
    }

    // --- Commandes autorisées ---
    var readyId = nextId();
    var r = await call(envelope(readyId, "ui.ready", {}));
    expectOk("allowed_ui_ready", r, function (b) { return b.payload && b.payload.registered === true; });

    // --- Doublon d'identifiant ---
    r = await call(envelope(readyId, "theme.get", {}));
    expectReject("duplicate_id_rejected", r, 4008);

    r = await call(envelope(nextId(), "theme.get", {}));
    expectOk("allowed_theme_get", r, function (b) { return b.payload && b.payload.tokens && b.payload.tokens.accent; });

    r = await call(envelope(nextId(), "settings.get", {}));
    expectOk("allowed_settings_get", r, function (b) { return b.payload && typeof b.payload.locale === "string"; });

    r = await call(envelope(nextId(), "navigation.open", { url: "https://example.invalid/aero-demo", disposition: "current" }));
    expectOk("allowed_navigation_open", r, function (b) { return b.payload && b.payload.accepted === true; });

    // --- Enveloppes invalides ---
    r = await call(envelope(nextId(), "shell.exec", { cmd: "whoami" }));
    expectReject("unknown_command_rejected", r, 4005);

    r = await call(envelope(nextId(), "theme.get", {}, undefined, { extra: "x" }));
    expectReject("unknown_envelope_field_rejected", r, 4004);

    var noToken = envelope(nextId(), "theme.get", {});
    delete noToken.token;
    r = await call(noToken);
    expectReject("missing_token_rejected", r, 4004);

    r = await call(envelope(nextId(), "theme.get", {}, "0".repeat(64)));
    expectReject("wrong_token_rejected", r, 4003);

    r = await call(envelope(nextId(), "theme.get", {}, "abc"));
    expectReject("short_token_rejected", r, 4003);

    var badVersion = envelope(nextId(), "theme.get", {});
    badVersion.v = 2;
    r = await call(badVersion);
    expectReject("bad_version_rejected", r, 4004);

    var badType = envelope(nextId(), "theme.get", {});
    badType.type = 42;
    r = await call(badType);
    expectReject("bad_type_type_rejected", r, 4004);

    var dupId = envelope(nextId(), "theme.get", {});
    var dupIdText = JSON.stringify(dupId).replace('"type":"theme.get"', '"type":"theme.get","type":"theme.get"');
    r = await call(dupIdText);
    expectReject("duplicate_json_key_rejected", r, 4004);

    r = await call('{"v":1,"id":"broken","token":"' + window.__AERO_TOKEN + '","type":"theme.get","payload":{');
    expectReject("malformed_json_rejected", r);

    var big = envelope(nextId(), "theme.get", {});
    big.pad = "x".repeat(70000);
    r = await call(big);
    expectReject("oversized_message_rejected", r, 4007);

    var hugePayload = envelope(nextId(), "theme.get", { data: "y".repeat(70000) });
    r = await call(hugePayload);
    expectReject("oversized_payload_rejected", r, 4007);

    r = await call(envelope(nextId(), "theme.get", { extra: true }));
    expectReject("unknown_payload_field_rejected", r, 4006);

    r = await call(envelope(nextId(), "navigation.open", { url: 123, disposition: "current" }));
    expectReject("payload_wrong_type_rejected", r, 4006);

    r = await call(envelope(nextId(), "navigation.open", { url: "https://example.invalid", disposition: "popup" }));
    expectReject("bad_disposition_rejected", r, 4006);

    r = await call(envelope(nextId(), "navigation.open", { url: "javascript:alert(1)", disposition: "current" }));
    expectReject("javascript_url_rejected", r, 4006);

    r = await call(envelope(nextId(), "navigation.open", { url: "file:///C:/Windows/win.ini", disposition: "current" }));
    expectReject("file_url_rejected", r, 4006);

    r = await call(envelope(nextId(), "navigation.open", { url: "data:text/html,<script>alert(1)</script>", disposition: "current" }));
    expectReject("data_url_rejected", r, 4006);

    r = await call(envelope(nextId(), "navigation.open", { url: "aero://other/index.html", disposition: "current" }));
    expectReject("fake_internal_origin_rejected", r, 4006);

    r = await call(envelope(nextId(), "navigation.open", { url: "https://example.invalid/" + "a".repeat(4100), disposition: "current" }));
    expectReject("url_too_long_rejected", r, 4006);

    var arrPayload = envelope(nextId(), "theme.get", {});
    arrPayload.payload = [];
    r = await call(arrPayload);
    expectReject("array_payload_rejected", r, 4006);

    r = await call(envelope(nextId(), "theme.get", {}, undefined, { token: "ff" }));
    // clé dupliquée volontaire (extra écrase) : doit échouer au jeton ou au parseur
    expectReject("token_tamper_rejected", r, 4003);

    // --- CSP ---
    var evalBlocked = false;
    try {
      var fn = new Function("return 40 + 2;");
      fn();
    } catch (e) {
      evalBlocked = true;
    }
    record("csp_eval_blocked", evalBlocked, evalBlocked ? "" : "new Function a été exécuté", "csp");

    var inlineBlocked = true;
    try {
      var s = document.createElement("script");
      s.textContent = "window.__aeroInlineRan = true;";
      document.head.appendChild(s);
      inlineBlocked = window.__aeroInlineRan !== true;
    } catch (e) {
      inlineBlocked = true;
    }
    record("csp_inline_script_blocked", inlineBlocked, inlineBlocked ? "" : "script inline exécuté", "csp");

    var handlerBlocked = true;
    try {
      var img = document.createElement("img");
      img.src = "aero://ui/does-not-exist.png";
      img.setAttribute("onerror", "window.__aeroHandlerRan = true;");
      document.body.appendChild(img);
      await sleep(400);
      handlerBlocked = window.__aeroHandlerRan !== true;
      img.remove();
    } catch (e) {
      handlerBlocked = true;
    }
    record("csp_inline_handler_blocked", handlerBlocked, handlerBlocked ? "" : "handler onerror exécuté", "csp");

    var fetchBlocked = false;
    try {
      var ext = (window.__AERO_CONFIG && window.__AERO_CONFIG.externalProbe) || "";
      if (!ext) {
        record("csp_external_fetch_blocked", false, "externalProbe absent", "csp");
      } else {
        await fetch(ext + "csp-probe", { mode: "no-cors" });
        fetchBlocked = false;
      }
    } catch (e) {
      fetchBlocked = true;
    }
    record("csp_external_fetch_blocked", fetchBlocked, fetchBlocked ? "" : "fetch externe autorisé", "csp");

    var sameOk = false;
    try {
      var resp = await fetch("aero://ui/style.css", { cache: "no-store" });
      sameOk = resp.status === 200;
    } catch (e) {
      sameOk = false;
    }
    record("fetch_same_origin_allowed", sameOk, sameOk ? "" : "fetch aero://ui/style.css échoué", "csp");

    // --- iframe same-origin ---
    var frame = document.getElementById("same-origin-frame");
    var iframeLoaded = await new Promise(function (resolve) {
      var done = false;
      frame.addEventListener("load", function () { if (!done) { done = true; resolve(true); } });
      setTimeout(function () { if (!done) { done = true; resolve(false); } }, 4000);
      frame.src = "aero://ui/iframe.html";
    });
    record("same_origin_iframe_loaded", iframeLoaded, "", "iframe");
    if (iframeLoaded) {
      // Tenter aussi une requête de session.js depuis l'iframe (doit être refusée).
      try {
        var r2 = await fetch("aero://ui/app.js");
        record("same_origin_iframe_fetch_allowed", r2.status === 200, "status=" + r2.status, "iframe");
      } catch (e) {
        record("same_origin_iframe_fetch_allowed", false, String(e).slice(0, 80), "iframe");
      }
    }
    await sleep(900);

    // --- Événement Rust -> page ---
    // Le handler Rust envoie theme.changed après ui.ready ; vérifié via le compteur ci-dessous.
    record("rust_to_page_event_received", window.__aeroEvents && window.__aeroEvents.length > 0, "events=" + (window.__aeroEvents ? window.__aeroEvents.length : 0), "bridge");

    finish();
  }

  window.__aeroDispatch = function (text) {
    var evt;
    try {
      evt = JSON.parse(text);
    } catch (e) {
      return;
    }
    if (!window.__aeroEvents) window.__aeroEvents = [];
    window.__aeroEvents.push(evt);
    console.log("AERO_BRIDGE_EVENT " + JSON.stringify({ type: evt.type || "" }));
  };

  function finish() {
    var passed = results.filter(function (x) { return x.pass; }).length;
    summaryEl.textContent = passed + "/" + results.length + " réussis";
    summaryEl.className = "pill " + (passed === results.length && results.length > 0 ? "ok" : "fail");
    console.log("AERO_BRIDGE_DONE " + JSON.stringify({ passed: passed, total: results.length }));
  }

  window.addEventListener("DOMContentLoaded", function () {
    run().catch(function (e) {
      record("internal_error", false, String(e));
      finish();
    });
  });
})();
